//! Fase 3 · Control desde el celular (solo red local, apagado por defecto). En Configuración →
//! Agentes se enciende el servidor de `kuntur-remote`: escucha solo en la IP privada de la PC,
//! muestra un código QR con la URL de emparejamiento (token de un solo uso) y la página del celular
//! ve el estado de los agentes y puede responder Permitir / Denegar (permisos y guardarraíl) o
//! mandar un texto corto a una sesión que espera.
//!
//! Liviano: el estado se publica solo cuando cambia, desde lecturas que ya existen (el monitor del
//! workspace y los eventos de los ganchos); la página lo espera por *long-poll*. Un único temporizador
//! de 60 s (solo con el servidor encendido) lo apaga tras N horas sin uso. El interruptor no se
//! guarda: nunca arranca solo al abrir Kuntur. Riesgos y límites en `docs/control-movil.md`.

use std::net::IpAddr;

use kuntur_agents::Answer;
use kuntur_hook::{GuardReply, HookEvent};
use kuntur_remote::qr::QrMatrix;
use kuntur_remote::{Action, RemoteServer, ServerOptions, Snapshot};

use super::*;
use crate::i18n::{T, t};
use crate::mobile::{LastMessages, agent_info};
use crate::sidebar::AgentStatus;

/// Cada cuánto se mira si pasó el tiempo sin uso (solo con el servidor encendido).
const IDLE_CHECK: Duration = Duration::from_secs(60);
/// Lado del código QR en pantalla (px).
const QR_SIDE: f32 = 168.0;

#[derive(Default)]
pub(super) struct MobileState {
    server: Option<RemoteServer>,
    /// URL de emparejamiento vigente y su QR (se rehace solo si cambia).
    url: Option<String>,
    qr: Option<QrMatrix>,
    devices: usize,
    error: Option<String>,
    messages: LastMessages,
    _actions: Option<Task<()>>,
    _idle: Option<Task<()>>,
}

impl MobileState {
    pub(super) fn is_on(&self) -> bool {
        self.server.is_some()
    }
}

impl Workspace {
    /// Configuración: encender o apagar el servidor.
    pub(super) fn set_mobile(&mut self, on: bool, cx: &mut Context<Self>) {
        if on {
            self.mobile_start(None, cx);
        } else {
            self.mobile_stop(cx);
        }
    }

    /// Enciende el servidor. `ip` = la de la prueba de humo (127.0.0.1); si no, la de la red local.
    fn mobile_start(&mut self, ip: Option<IpAddr>, cx: &mut Context<Self>) {
        if self.mobile.is_on() {
            return;
        }
        self.mobile.error = None;
        let Some(ip) = ip.or_else(kuntur_remote::net::lan_ip) else {
            self.mobile.error = Some(t(T::MobileNoLan).to_string());
            cx.notify();
            return;
        };
        let token = match kuntur_remote::auth::random_hex(16) {
            Ok(tk) => tk,
            Err(e) => {
                self.mobile.error = Some(e);
                cx.notify();
                return;
            }
        };
        let (tx, rx) = smol::channel::bounded::<Action>(32);
        let opts = ServerOptions {
            ip,
            port: self.settings.mobile_port,
            token,
        };
        let server = RemoteServer::start(opts, move |a| {
            let _ = tx.try_send(a);
        });
        match server {
            Ok(server) => self.mobile.server = Some(server),
            Err(e) => {
                self.mobile.error = Some(e.to_string());
                cx.notify();
                return;
            }
        }
        self.mobile._actions = Some(cx.spawn(async move |this, cx| {
            while let Ok(action) = rx.recv().await {
                if this.update(cx, |w, cx| w.mobile_action(action, cx)).is_err() {
                    break;
                }
            }
        }));
        self.mobile._idle = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(IDLE_CHECK).await;
                let Ok(expired) = this.update(cx, |w, _| {
                    let hours = w.settings.mobile_idle_hours;
                    w.mobile.server.as_ref().is_some_and(|s| {
                        kuntur_remote::auth::idle_expired(s.last_use(), std::time::Instant::now(), hours)
                    })
                }) else {
                    break;
                };
                if expired {
                    let _ = this.update(cx, |w, cx| {
                        w.mobile_stop(cx);
                        w.show_notice(t(T::MobileStopped), cx);
                    });
                    break;
                }
            }
        }));
        self.mobile_publish(cx);
        cx.notify();
    }

    fn mobile_stop(&mut self, cx: &mut Context<Self>) {
        let messages = std::mem::take(&mut self.mobile.messages);
        self.mobile = MobileState {
            messages,
            ..Default::default()
        };
        cx.notify();
    }

    /// Cada evento de los ganchos (desde `apply_hook_events`): el último mensaje del agente.
    pub(super) fn mobile_note_event(&mut self, ev: &HookEvent) {
        if self.mobile.is_on() {
            self.mobile.messages.note(ev);
        }
    }

    /// Publica el estado si el servidor está encendido (desde el monitor y los eventos). El servidor
    /// solo despierta a los celulares si cambió algo.
    pub(super) fn mobile_publish(&mut self, cx: &mut Context<Self>) {
        if !self.mobile.is_on() {
            return;
        }
        let snapshot = self.mobile_snapshot(cx);
        let Some(server) = &self.mobile.server else {
            return;
        };
        server.publish(snapshot);
        // Emparejar gasta el token: la tarjeta de Configuración cambia de texto.
        let (url, devices) = (server.pairing_url(), server.devices());
        if url != self.mobile.url || devices != self.mobile.devices {
            self.mobile.qr = url.as_deref().and_then(kuntur_remote::qr::encode);
            self.mobile.url = url;
            self.mobile.devices = devices;
            cx.notify();
        }
    }

    fn mobile_snapshot(&mut self, cx: &App) -> Snapshot {
        let rows = self.agent_rows(cx);
        let live: HashSet<String> = rows
            .iter()
            .filter_map(|r| self.token_of(r.session_id, r.docked).cloned())
            .collect();
        self.mobile.messages.retain(|tk| live.contains(tk));
        let agents = rows
            .iter()
            .filter_map(|r| {
                let token = self.token_of(r.session_id, r.docked)?;
                let label = t(AgentStatus::of(r).label());
                Some(agent_info(r, token, label, self.mobile.messages.get(token)))
            })
            .collect();
        let guards = self
            .guard_pending()
            .into_iter()
            .map(|(id, token, reason, command)| kuntur_remote::GuardInfo {
                id,
                session: self.guard_session_name(&token).unwrap_or_default(),
                reason,
                command,
            })
            .collect();
        Snapshot { agents, guards }
    }

    fn guard_session_name(&self, token: &str) -> Option<String> {
        self.sessions.iter().find_map(|e| {
            [false, true]
                .into_iter()
                .any(|d| self.token_of(e.id, d).is_some_and(|tk| tk == token))
                .then(|| e.name.clone())
        })
    }

    /// Una acción del celular (ya validada por el servidor contra el último estado).
    fn mobile_action(&mut self, action: Action, cx: &mut Context<Self>) {
        match action {
            Action::Guard { id, allow } => {
                let reply = if allow { GuardReply::Allow } else { GuardReply::Deny };
                self.answer_guard(id, reply, cx);
            }
            Action::Permission { id, allow } => {
                let row = self
                    .agent_rows(cx)
                    .into_iter()
                    .find(|r| self.token_of(r.session_id, r.docked).is_some_and(|tk| *tk == id));
                if let Some(r) = row {
                    let answer = if allow { Answer::Allow } else { Answer::Deny };
                    self.answer_permission(r.session_id, r.docked, &r.agent, answer, cx);
                }
            }
            Action::Send { id, text } => {
                let place = self.sessions.iter().find_map(|e| {
                    [false, true]
                        .into_iter()
                        .find(|&d| self.token_of(e.id, d).is_some_and(|tk| *tk == id))
                        .map(|d| (e.id, d))
                });
                if let Some(view) = place.and_then(|(sid, docked)| self.terminal(sid, docked)) {
                    view.read(cx).paste_and_submit(text);
                }
            }
        }
        self.mobile_publish(cx);
    }

    fn mobile_new_code(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = &self.mobile.server {
            if let Err(e) = s.new_pairing() {
                self.mobile.error = Some(e.to_string());
            }
            self.mobile_publish(cx);
        }
        cx.notify();
    }

    fn mobile_revoke(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = &self.mobile.server {
            s.revoke_all();
            self.mobile_publish(cx);
        }
        cx.notify();
    }

    /// Prueba de humo: `KUNTUR_SMOKE_MOBILE` enciende el servidor en 127.0.0.1 (sin tocar el
    /// firewall ni la red) y escribe la URL de emparejamiento en el archivo
    /// `KUNTUR_SMOKE_MOBILE_URL` (para abrir la página con Edge sin cabeza). Nada se guarda.
    pub(super) fn smoke_mobile(&mut self, cx: &mut Context<Self>) {
        if std::env::var_os("KUNTUR_SMOKE_MOBILE").is_none() {
            return;
        }
        self.config_path = None;
        self.settings.mobile_port = 0;
        self.mobile_start(Some(IpAddr::from([127, 0, 0, 1])), cx);
        if let (Ok(file), Some(url)) = (std::env::var("KUNTUR_SMOKE_MOBILE_URL"), self.mobile.url.clone()) {
            let _ = std::fs::write(file, url);
        }
    }

    // ── Dibujo (Configuración) ──────────────────────────────────────────────

    /// Tarjeta del emparejamiento: el QR y la URL, o "emparejado", o apagado / error.
    pub(super) fn mobile_pair_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let note = |text: String, color: Hsla| {
            div()
                .px(px(16.))
                .py(px(12.))
                .text_size(px(12.))
                .text_color(color)
                .child(text)
                .into_any_element()
        };
        if let Some(e) = &self.mobile.error {
            return note(e.clone(), c.error);
        }
        if !self.mobile.is_on() {
            return note(t(T::MobileOff).to_string(), c.muted);
        }
        let devices = format!("{} {}", self.mobile.devices, t(T::MobileDevices));
        let buttons = h_flex()
            .gap(px(8.))
            .child(self.mobile_button("mobile-new-code", t(T::MobileNewCode), cx, |w, cx| {
                w.mobile_new_code(cx);
            }))
            .when(self.mobile.devices > 0, |d| {
                d.child(self.mobile_button("mobile-revoke", t(T::MobileRevoke), cx, |w, cx| {
                    w.mobile_revoke(cx);
                }))
            });
        let info = v_flex()
            .flex_1()
            .min_w_0()
            .gap(px(8.))
            .child(div().text_size(px(12.5)).child(if self.mobile.url.is_some() {
                t(T::MobileScan)
            } else {
                t(T::MobilePaired)
            }))
            .when_some(self.mobile.url.clone(), |d, url| {
                d.child(
                    div()
                        .font_family(self.mono_font.clone())
                        .text_size(px(11.5))
                        .text_color(c.muted)
                        .child(url),
                )
            })
            .child(div().text_size(px(12.)).text_color(c.muted).child(devices))
            .child(buttons)
            .child(div().text_size(px(11.5)).text_color(c.warn).child(t(T::MobileRisk)));
        h_flex()
            .px(px(16.))
            .py(px(14.))
            .gap(px(18.))
            .items_start()
            .when_some(self.mobile.qr.as_ref(), |d, qr| d.child(qr_element(qr)))
            .child(info)
            .into_any_element()
    }

    fn mobile_button(
        &self,
        id: &'static str,
        label: &'static str,
        cx: &mut Context<Self>,
        on_click: fn(&mut Workspace, &mut Context<Workspace>),
    ) -> AnyElement {
        let c = &self.colors;
        let hover = c.hover;
        let (_, picked) = super::settings_view::segmented_colors(c);
        div()
            .id(id)
            .flex_shrink_0()
            .px(px(12.))
            .h(px(26.))
            .flex()
            .items_center()
            .rounded(px(7.))
            .bg(picked)
            .border_1()
            .border_color(c.border)
            .text_size(px(12.))
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .on_click(cx.listener(move |this, _, _, cx| on_click(this, cx)))
            .child(label)
            .into_any_element()
    }
}

/// El código QR: módulos negros sobre blanco (con su margen), pintados por tramos en un `canvas`.
fn qr_element(qr: &QrMatrix) -> AnyElement {
    const QUIET: usize = 2;
    let modules = qr.size + 2 * QUIET;
    let runs = qr.runs();
    div()
        .size(px(QR_SIDE))
        .flex_shrink_0()
        .rounded(px(8.))
        .bg(gpui_kit::white())
        .relative()
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, (), window, _| {
                    let cell = bounds.size.width.as_f32() / modules as f32;
                    let (x0, y0) = (bounds.origin.x.as_f32(), bounds.origin.y.as_f32());
                    for &(y, x, len) in &runs {
                        let origin = point(px(x0 + (x + QUIET) as f32 * cell), px(y0 + (y + QUIET) as f32 * cell));
                        // Un poco más alto que la celda: sin rayas entre filas al redondear.
                        let area = size(px(len as f32 * cell), px(cell + 0.5));
                        window.paint_quad(fill(Bounds::new(origin, area), gpui_kit::black()));
                    }
                },
            )
            .absolute()
            .size_full(),
        )
        .into_any_element()
}

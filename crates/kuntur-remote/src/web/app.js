// Control desde el celular (Kuntur, Fase 3). Sin frameworks: espera el estado por long-poll
// (/api/state?since=N responde al cambiar algo o a los 25 s) y lo dibuja con textContent (nunca
// innerHTML con datos). Solo tres acciones: permiso, guardarraíl y un texto corto.
"use strict";

// Fuera el token de la barra de direcciones (ya se cambió por la cookie).
if (location.search) history.replaceState(null, "", "/");

const es = (navigator.language || "es").toLowerCase().startsWith("es");
const T = es ? {
  agents: "Agentes", guards: "Comandos peligrosos", empty: "No hay agentes abiertos en Kuntur.",
  allow: "Permitir", deny: "Denegar", once: "Permitir una vez", send: "Enviar", placeholder: "Responder…",
  asks: "Pide permiso:", offline: "Sin conexión", stale: "Ya no aplica", done: "Enviado", error: "No se pudo enviar",
} : {
  agents: "Agents", guards: "Dangerous commands", empty: "No agents open in Kuntur.",
  allow: "Allow", deny: "Deny", once: "Allow once", send: "Send", placeholder: "Reply…",
  asks: "Asks permission:", offline: "Offline", stale: "No longer applies", done: "Sent", error: "Could not send",
};
document.documentElement.lang = es ? "es" : "en";
for (const el of document.querySelectorAll("[data-t]")) el.textContent = T[el.dataset.t];

const $ = (id) => document.getElementById(id);
let version = 0;
// Texto en edición: no se pierde al redibujar.
const drafts = new Map();

function el(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
}

function toast(text) {
  const t = $("toast");
  t.textContent = text;
  t.style.display = "block";
  clearTimeout(toast.timer);
  toast.timer = setTimeout(() => { t.style.display = "none"; }, 2500);
}

async function act(body, buttons) {
  buttons.forEach((b) => { b.disabled = true; });
  try {
    const r = await fetch("/api/action", {
      method: "POST",
      headers: { "Content-Type": "application/json", "X-Kuntur": "1" },
      body: JSON.stringify(body),
      credentials: "same-origin",
    });
    toast(r.ok ? T.done : r.status === 409 ? T.stale : T.error);
    return r.ok;
  } catch {
    toast(T.error);
    return false;
  } finally {
    buttons.forEach((b) => { b.disabled = false; });
  }
}

function yesNo(yesText, onYes, onNo) {
  const row = el("div", "row");
  const no = el("button", "no", T.deny);
  const yes = el("button", "yes", yesText);
  yes.onclick = () => onYes([yes, no]);
  no.onclick = () => onNo([yes, no]);
  row.append(no, yes);
  return row;
}

function guardCard(g) {
  const c = el("div", "card guard");
  const top = el("div", "top");
  top.append(el("span", "name", g.session));
  c.append(top, el("div", "ask", g.reason), el("code", null, g.command));
  c.append(yesNo(T.once,
    (b) => act({ kind: "guard", id: g.id, allow: true }, b),
    (b) => act({ kind: "guard", id: g.id, allow: false }, b)));
  return c;
}

function agentCard(a) {
  const c = el("div", "card");
  const top = el("div", "top");
  top.append(el("span", "name", a.agent), el("span", "chip " + a.state, a.label));
  c.append(top, el("div", "sub", a.session));
  if (a.message) c.append(el("div", "msg", a.message));
  if (a.permission) {
    const ask = el("div", "ask", T.asks);
    ask.append(el("code", null, a.permission));
    c.append(ask);
  }
  if (a.can_answer) {
    c.append(yesNo(T.allow,
      (b) => act({ kind: "permission", id: a.id, allow: true }, b),
      (b) => act({ kind: "permission", id: a.id, allow: false }, b)));
  }
  if (a.can_send) {
    const row = el("div", "row");
    const input = el("input");
    input.maxLength = 500;
    input.placeholder = T.placeholder;
    input.enterKeyHint = "send";
    input.value = drafts.get(a.id) || "";
    input.oninput = () => drafts.set(a.id, input.value);
    const btn = el("button", "yes", T.send);
    const send = async () => {
      const text = input.value.trim();
      if (!text) return;
      if (await act({ kind: "send", id: a.id, text }, [btn])) {
        drafts.delete(a.id);
        input.value = "";
      }
    };
    btn.onclick = send;
    input.onkeydown = (e) => { if (e.key === "Enter") send(); };
    row.append(input, btn);
    c.append(row);
  }
  return c;
}

function render(s) {
  // No se redibuja mientras se escribe (se perdería el foco del teclado del celular).
  const typing = document.activeElement && document.activeElement.tagName === "INPUT";
  $("guards").hidden = s.guards.length === 0;
  $("guard-list").replaceChildren(...s.guards.map(guardCard));
  if (!typing) $("agent-list").replaceChildren(...s.agents.map(agentCard));
  $("empty").hidden = s.agents.length > 0;
  $("empty").textContent = T.empty;
}

async function loop() {
  for (;;) {
    try {
      const r = await fetch("/api/state?since=" + version, { credentials: "same-origin", cache: "no-store" });
      if (r.status === 401) { location.reload(); return; }
      if (!r.ok) throw new Error(String(r.status));
      const s = await r.json();
      $("dot").className = "on";
      $("net").textContent = "";
      if (s.v !== version) { version = s.v; render(s); }
    } catch {
      $("dot").className = "";
      $("net").textContent = T.offline;
      await new Promise((ok) => setTimeout(ok, 5000));
    }
  }
}

loop();

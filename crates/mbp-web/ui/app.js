// MBP 2.0 Oberfläche: ein Bereich je URL, echte Links, Daten aus /api/status (alle 3 s).
// Läuft in einem Abschluss, den der Server um app.js und allfällige Zusatzteile legt.
const $ = (s, r = document) => r.querySelector(s);
const $$ = (s, r = document) => [...r.querySelectorAll(s)];
const MINUS = "\u2212", NNBSP = "\u202f";
const esc = (s) => String(s == null ? "" : s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
const nf = (v, d = 0) => v == null || isNaN(v) ? "–" : (v < 0 ? MINUS : "") + Math.abs(v).toLocaleString("de-AT", { minimumFractionDigits: d, maximumFractionDigits: d });
const unit = (v, u, d = 0) => v == null || isNaN(v) ? '<span class="na">–</span>' : nf(v, d) + "<i>" + NNBSP + u + "</i>";
const nb = (s) => esc(s).replace(/-/g, "\u2011");
const dur = (s) => s == null ? "–" : s < 90 ? nf(s) + NNBSP + "s" : s < 5400 ? nf(s / 60) + NNBSP + "min" : s < 172800 ? nf(s / 3600) + NNBSP + "h" : nf(s / 86400) + NNBSP + "d";
const ago = (t) => t ? dur(Math.max(0, Date.now() / 1000 - t)) : "–";
const ms = (d) => d && d.latency_ms && d.latency_ms.gesamt_geraet && d.latency_ms.gesamt_geraet.n ? d.latency_ms.gesamt_geraet.median : null;
const LAT_WARN = 500; // ms, Schwelle für die Warnung (Vorschlag)
const OFFLINE_TIP = "Keine Verbindung zum Proxy", RO_TIP = "Nur Ansicht: dieser Rechner gehört zu keinem Admin-Netz";

const I = { // Bereichssymbole 20 px, Strich 1,5 (frei gezeichnet)
  home: '<rect x="3" y="3" width="6" height="6" rx="1"/><rect x="11" y="3" width="6" height="6" rx="1"/><rect x="3" y="11" width="6" height="6" rx="1"/><rect x="11" y="11" width="6" height="6" rx="1"/>',
  dev: '<rect x="3" y="4" width="14" height="9" rx="2"/><path d="M7 13v3M13 13v3"/>',
  sys: '<circle cx="5" cy="14" r="2.2"/><circle cx="15" cy="14" r="2.2"/><circle cx="10" cy="5" r="2.2"/><path d="M8.9 6.9 6.1 12M11.1 6.9l2.8 5.1M7.2 14h5.6"/>',
  stat: '<path d="M5 16V9M10 16V4M15 16v-5"/>',
  lat: '<path d="M3 15a7 7 0 0 1 14 0"/><path d="M10 15l3.5-4.5"/>',
  auto: '<path d="M16 10a6 6 0 1 1-2-4.5"/><path d="M14.5 2.5V6H11"/>',
  set: '<circle cx="10" cy="10" r="2.5"/><path d="M10 2.5v2M10 15.5v2M2.5 10h2M15.5 10h2M4.7 4.7l1.4 1.4M13.9 13.9l1.4 1.4M4.7 15.3l1.4-1.4M13.9 6.1l1.4-1.4"/>',
  info: '<circle cx="10" cy="10" r="7.5"/><path d="M10 9v5M10 6.2v.1"/>',
  lock: '<rect x="4.5" y="9" width="11" height="8" rx="1.5"/><path d="M7 9V6.5a3 3 0 0 1 6 0V9"/>',
  pro: '<path d="M10 2.5c.6 4 3.5 6.9 7.5 7.5-4 .6-6.9 3.5-7.5 7.5-.6-4-3.5-6.9-7.5-7.5 4-.6 6.9-3.5 7.5-7.5z"/>',
};
const svg = (k, n = 20) => '<svg width="' + n + '" height="' + n + '" viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">' + I[k] + "</svg>";
const CHEV = '<svg class="chev" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true"><path d="M6 3l5 5-5 5"/></svg>';
const SEP = '<svg width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true"><path d="M4.5 2.5 8 6l-3.5 3.5"/></svg>';
const EXT = '<svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true"><path d="M9 2.5h4.5V7M13.5 2.5 7.5 8.5M11.5 9.5v3a1 1 0 0 1-1 1h-7a1 1 0 0 1-1-1v-7a1 1 0 0 1 1-1h3"/></svg>';
const XICON = '<svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true"><path d="M3 3l10 10M13 3 3 13"/></svg>';

const NAV = [["Übersicht", "/", "home"], ["Geräte", "/geraete", "dev"], ["Systeme", "/systeme", "sys"], ["Statistik", "/statistik", "stat"],
  ["Latenz", "/latenz", "lat"], ["Automatik", "/automatik", "auto"], null, ["Einstellungen", "/einstellungen", "set"], ["Info", "/info", "info"]];
const FB = [["durchreichen", "Fehler melden"], ["letzter:30", "letzter Wert ≤ 30 s"], ["letzter:60", "letzter Wert ≤ 60 s"], ["letzter:300", "letzter Wert ≤ 5 min"], ["wiederholen:2", "2× wiederholen"], ["wiederholen:3", "3× wiederholen"]];
const MODES = [["normal", "Normal"], ["getrennt", "Getrennt"], ["demo", "Demo"]];

let S = null, lastOk = null, offline = false, firstLoad = true, hist = {}, regQuery = "", pauseMin = 60, pauseSet = null, statFilter = "alle", popBusy = false;
const dirtyCards = new Set();
const path = location.pathname.replace(/\/+$/, "") || "/";
const seg = path.split("/").filter(Boolean);
const P = () => (S && S.produkt) || {};
const pro = () => !!P().pro;
// Erweiterungspunkte für Zusatzteile (Pro-Ausgabe); ohne sie bleiben alle leer.
const X = { strip: null, frei: false, warn: [], tiles: [], devTabs: [], cards: [], pages: [], loaded: [], rendered: [], dirty: [], click: [], button: [], change: [], input: [] };

// ---- Theme (mbp.theme: auto | hell | dunkel) -------------------------------------------
const THEMES = [["hell", "Hell"], ["dunkel", "Dunkel"], ["auto", "Wie System"]];
function themeGet() { const v = localStorage.getItem("mbp.theme"); return v === "dark" ? "dunkel" : v === "light" ? "hell" : ["auto", "hell", "dunkel"].includes(v) ? v : "auto"; }
function themeSet(v) { localStorage.setItem("mbp.theme", v); themeApply(); }
function themeApply() {
  const v = themeGet(), dark = v === "dunkel" || (v === "auto" && matchMedia("(prefers-color-scheme: dark)").matches);
  document.documentElement.setAttribute("data-theme", dark ? "dark" : "light");
  const ic = { hell: '<circle cx="8" cy="8" r="3"/><path d="M8 1.5v1.5M8 13v1.5M1.5 8H3M13 8h1.5M3.4 3.4l1 1M11.6 11.6l1 1M3.4 12.6l1-1M11.6 4.4l1-1"/>',
    dunkel: '<path d="M13 9.5A5.5 5.5 0 1 1 6.5 3 4.5 4.5 0 0 0 13 9.5z"/>', auto: '<circle cx="8" cy="8" r="5.5"/><path d="M8 2.5a5.5 5.5 0 0 1 0 11z" fill="currentColor"/>' };
  $("#thm").innerHTML = THEMES.map(([k, t]) => '<button role="radio" data-thm="' + k + '" aria-checked="' + (k === v) + '" tabindex="' + (k === v ? 0 : -1) + '" aria-label="' + t + '" title="Darstellung: ' + t + '">' +
    '<svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">' + ic[k] + "</svg></button>").join("");
  $$("#sheet [data-theme-set]").forEach((x) => { const on = x.dataset.themeSet === v; x.classList.toggle("on", on); x.setAttribute("aria-pressed", on); });
}
$("#thm").addEventListener("click", (e) => { const b = e.target.closest("[data-thm]"); if (b) { themeSet(b.dataset.thm); $('#thm [aria-checked="true"]').focus(); } });
// Radiogruppen (Darstellung, Modus): Pfeiltasten wählen das Nachbarfeld
document.addEventListener("keydown", (e) => {
  const b = e.target.closest && e.target.closest('[role="radio"]'); if (!b || !/^Arrow(Left|Right|Up|Down)$/.test(e.key) || popBusy) return;
  const g = [...b.parentElement.querySelectorAll('[role="radio"]')], i = g.indexOf(b), n = g[(i + (/Right|Down/.test(e.key) ? 1 : g.length - 1)) % g.length];
  e.preventDefault(); n.focus(); n.click();
});
matchMedia("(prefers-color-scheme: dark)").addEventListener("change", themeApply);

// ---- Navigation --------------------------------------------------------------------------
const activeNav = (u) => u === "/" ? path === "/" : path === u || path.startsWith(u + "/");
function navHtml() {
  const warnDev = S && S.devices.some((d) => d.enabled && !d.connected);
  const warnStat = S && statGer().some((g) => g.quote > 5);
  return "<ul>" + NAV.map((n) => {
    if (!n) return '<li class="sep" role="separator"></li>';
    const [t, u, ic] = n, cur = activeNav(u) ? ' aria-current="page"' : "";
    const warnSet = X.warn.some((f) => f(u));
    const w = (u === "/geraete" && warnDev) || (u === "/statistik" && warnStat) || warnSet ? '<i class="wdot" aria-hidden="true"></i>' : "";
    const pm = n[3] && !pro() ? '<span class="promark">Pro</span>' : "";
    const lbl = t + (w ? ", Hinweis" : "");
    return '<li><a href="' + u + '"' + cur + ' data-tip="' + lbl + (pm ? " (Pro)" : "") + '" aria-label="' + lbl + '">' + svg(ic) + w + "<span>" + t + pm + "</span></a></li>";
  }).join("") + "</ul>";
}
function crumbs(list) {
  const prev = list[list.length - 2];
  return '<nav class="crumbs" aria-label="Pfad"><ol>' + list.map((c, i) => {
    const last = i === list.length - 1, cls = c[2] ? ' class="dev" title="' + esc(c[0]) + '"' : "";
    return "<li>" + (i ? SEP : "") + (last ? "<span" + cls + ' aria-current="page">' + nb(c[0]) + "</span>" : '<a href="' + c[1] + '"' + cls + ">" + nb(c[0]) + "</a>") + "</li>";
  }).join("") + '</ol><a class="back" href="' + prev[1] + '">‹ ' + nb(prev[0]) + "</a></nav>";
}
const phead = (title, meta, right) => '<div class="phead"><div><h1 tabindex="-1">' + nb(title) + "</h1>" + (meta ? '<div class="meta">' + meta + "</div>" : "") + "</div>" + (right ? '<div class="right">' + right + "</div>" : "") + "</div>";
const card = (title, body, right, attrs) => '<section class="card"' + (attrs || "") + '><div class="chead"><h2>' + title + "</h2>" + (right ? '<div class="right">' + right + "</div>" : "") + "</div>" + body + "</section>";
const pill = (cls, t) => '<span class="pill p-' + cls + '">' + esc(t) + "</span>";
const proMark = () => pro() ? "" : '<span class="promark">Pro</span>';
const proLink = () => P().pro_url ? '<a href="' + esc(P().pro_url) + '" aria-label="Mehr erfahren über ' + esc(P().pro_kuerzel) + '">Mehr erfahren</a>' : "";
const freiLink = () => X.frei ? '<a href="/einstellungen#freischaltung" data-freilink>Freischalten</a>' : "";
const proRow = (text, extra) => '<aside class="prorow" aria-label="Pro-Funktion">' + svg("pro", 16) + "<span>" + text + "</span>" + (pro() ? "" : freiLink()) + proLink() + (extra || "") + "</aside>";
const proCard = (title, text) => card(title + " " + proMark(), '<aside class="procard" aria-label="Pro-Funktion"><span class="tico">' + svg("pro", 24) + "</span><span><span>" + esc(text) + "</span> " + freiLink() + " " + proLink() + "</span></aside>");

// ---- Menüblatt (unter 768 px) ----------------------------------------------------------
const sheet = $("#sheet"), menu = $("#menu");
$("#sheet .panel").insertAdjacentHTML("beforeend", '<div class="sheet-theme"><div class="seg wide" role="group" aria-label="Darstellung">' +
  THEMES.map(([k, t]) => '<button data-theme-set="' + k + '">' + t + "</button>").join("") + "</div></div>");
function sheetOpen(on) {
  sheet.classList.toggle("open", on); menu.setAttribute("aria-expanded", on);
  for (const el of [$("header"), $("#bands"), $(".app")]) el.inert = on;
  if (on) { const a = $("#side2 a"); a && a.focus(); } else menu.focus();
}
menu.addEventListener("click", () => sheetOpen(true));
sheet.addEventListener("click", (e) => {
  if (e.target.closest("[data-close]")) sheetOpen(false);
  const t = e.target.closest("[data-theme-set]"); if (t) themeSet(t.dataset.themeSet);
});
document.addEventListener("keydown", (e) => {
  if (!sheet.classList.contains("open")) return;
  if (e.key === "Escape") sheetOpen(false);
  if (e.key === "Tab") { const f = $$("a,button", sheet); const i = f.indexOf(document.activeElement);
    if (e.shiftKey && i <= 0) { f[f.length - 1].focus(); e.preventDefault(); } else if (!e.shiftKey && i === f.length - 1) { f[0].focus(); e.preventDefault(); } }
});
let tx = null; sheet.addEventListener("touchstart", (e) => { tx = e.touches[0].clientX; }, { passive: true });
sheet.addEventListener("touchend", (e) => { if (tx !== null && tx - e.changedTouches[0].clientX > 60) sheetOpen(false); tx = null; });
// Tooltip der Schiene: Escape blendet ihn aus, bis der Fokus wandert
$("#side").addEventListener("keydown", (e) => { const a = e.target.closest("a"); if (e.key === "Escape" && a) a.classList.add("notip"); });
$("#side").addEventListener("focusout", (e) => { const a = e.target.closest("a"); a && a.classList.remove("notip"); });

// ---- Daten -------------------------------------------------------------------------------
const devById = (id) => S.devices.find((d) => d.id === id);
/** Darf dieser Rechner bedienen? (admin_erlaubt aus /api/status) */
const ro = () => !!S && S.admin_erlaubt === false;
const ADM = () => (S && S.admin) || { netze: [], quelle: "datei" };
const NST = () => (S && S.nutzungsstatistik) || { an: false, art: "" };
const NV = () => (S && S.neue_version) || { verfuegbar: false, an: false };
/** Units der Registerliste, die häufigste zuerst. */
const devUnits = (d) => { const n = {}; for (const r of d.registers || []) n[r.unit] = (n[r.unit] || 0) + 1; return Object.keys(n).sort((a, b) => n[b] - n[a] || a - b); };
const unitTxt = (d) => { const u = devUnits(d); return u.length > 1 ? "mehrere (" + u.join(", ") + ")" : u[0] || "–"; };
const devSorted = () => [...S.devices].sort((a, b) => (b.typ === "solaredge") - (a.typ === "solaredge"));
const NL = () => S && S.netzladung;
const isMaster = (d) => !!NL() && NL().master === d.name;
let kwSel = Math.min(8.1, Math.max(0.5, +(localStorage.getItem("mbp.nl.kw") || 2)));
const kwTxt = (kw) => nf(kw, 1) + NNBSP + "kW";
const nlPill = () => { const n = NL(); return n && n.aktiv ? pill("live", (n.vollladung ? "Vollladung" : "lädt") + " · " + kwTxt(n.kw)) : ""; };
const joinAnd = (l) => l.length > 1 ? l.slice(0, -1).join(", ") + " und " + l[l.length - 1] : l.join("");
// System mit eigenem Schalter: das System, das am Master Schreibrecht hat (Name aus der Systemliste)
const nlSystem = (d) => S.systeme.some((s) => s.name === d.priority) ? d.priority : null;
function devState(d) {
  if (!d.enabled) return ["off", "deaktiviert"];
  if (!d.connected) return ["err", "nicht verbunden"];
  if (Object.values(d.modes || {}).includes("demo")) return ["demo", "Demo"];
  return ["ok", "verbunden"];
}
/** Pause aus dieser Seite: merkt sich Dauer und Endzeit, damit nur dann ein Dauer-Chip markiert ist (nach Neuladen oder fremder Pause keiner) */
const pauseBis = () => { const bis = Math.round(Date.now() / 1000 + pauseMin * 60); pauseSet = { m: pauseMin, bis }; return { stellung: "pause", bis }; };
const restMin = () => S.schalter.bis ? Math.max(0, Math.round((S.schalter.bis - Date.now() / 1000) / 60)) : 0;
function autoState() {
  const w = S.schalter.wirksam;
  if (w === "pause") return ["warn", "Pause", "noch " + restMin() + NNBSP + "min"];
  return w === "ein" ? ["ok", "Ein", "Schreibzugriffe erlaubt"] : ["off", "Aus", "Schreibzugriffe gesperrt"];
}
function totals() {
  let req = 0, err = 0, rate = 0;
  for (const t of S.statistik || []) { req += t.anfragen; err += t.fehler; rate += t.je_min_stunde || 0; }
  return { req, quote: req ? 100 * err / req : null, rate: req ? rate : null };
}
function latAll() {
  const v = S.devices.map((d) => d.latency_ms || {}).filter((l) => l.gesamt_geraet && l.gesamt_geraet.n);
  if (!v.length) return {};
  const n = v.reduce((s, l) => s + l.gesamt_geraet.n, 0);
  return { mittel: v.reduce((s, l) => s + l.gesamt_geraet.mittel * l.gesamt_geraet.n, 0) / n, p95: Math.max(...v.map((l) => l.gesamt_geraet.p95)),
    max: Math.max(...v.map((l) => l.gesamt_geraet.max)), proxy: v.reduce((s, l) => s + (l.zusatz_proxy_ms || 0), 0) / v.length };
}
const sysModes = (name) => S.devices.filter((d) => (d.modes || {})[name] && d.modes[name] !== "normal");
const fbKey = (f) => !f || f.art === "durchreichen" ? "durchreichen" : f.art === "letzter" ? "letzter:" + (f.max_alter || 30) : "wiederholen:" + (f.versuche || 2);
const fbText = (k) => (FB.find((x) => x[0] === k) || [k, k])[1];

async function api(p, body) {
  const r = await fetch(p, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body || {}) });
  const j = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(j.error || "Fehler " + r.status);
  return j;
}
async function act(p, body, ok) { try { await api(p, body); if (ok) toast(ok); } catch (e) { toast(e.message, true); } await load(); }
function toast(t, bad) {
  let el = $("#toast"); if (!el) { el = document.createElement("div"); el.id = "toast"; el.setAttribute("role", "status"); document.body.appendChild(el); }
  el.className = "toast" + (bad ? " bad" : ""); el.textContent = t; clearTimeout(el._t); el._t = setTimeout(() => el.remove(), 5000);
}

// ---- Kopfzeile, Bänder ------------------------------------------------------------------
function head() {
  const en = S.devices.filter((d) => d.enabled), n = en.length, c = en.filter((d) => d.connected).length;
  const pd = $("#pd"), full = c + "/" + n + " Geräte";
  pd.querySelector("i").className = "d-" + (c === n ? "ok" : c === 0 ? "err" : "warn");
  pd.querySelector(".l").textContent = full; pd.querySelector(".s").textContent = c + "/" + n; pd.setAttribute("aria-label", full + " verbunden");
  const [ac, at] = autoState(), pa = $("#pa"), long = at === "Pause" ? "Pause · " + restMin() + NNBSP + "min" : "Automatik " + at.toLowerCase();
  pa.querySelector("i").className = "d-" + ac; pa.querySelector(".l").textContent = long;
  pa.querySelector(".s").textContent = at === "Pause" ? restMin() + NNBSP + "min" : at; pa.setAttribute("aria-label", long);
  let b = "";
  if (offline) b += '<div class="band err" role="alert">Keine Verbindung zum Proxy. Werte sind von ' + esc(lastOk || "–") + ".</div>";
  if (S.schalter.wirksam !== "ein") b += '<div class="band warn">' + (S.schalter.wirksam === "pause" ? "Automatik pausiert, noch " + restMin() + NNBSP + "min: Schreibzugriffe gesperrt." : "Automatik aus: Schreibzugriffe gesperrt.") + (path === "/automatik" ? "" : ' <a href="/automatik">Ändern</a>') + "</div>";
  if (ro()) b += '<div class="band warn ro">' + svg("lock", 16) + "<span><b>Nur Ansicht.</b> Ändern kannst Du hier nur von einem Rechner im Netz " + esc(ADM().netze.join(", ")) + " aus.</span></div>";
  morph($("#bands"), b); morph($("#side"), navHtml()); morph($("#side2"), navHtml());
  morph($("#ver"), verKopf()); neuPille();
}

// ---- Seiten ------------------------------------------------------------------------------
/** Kurzname eines Speichers in Ladestand-Listen: A1, A2, A3 … in der Reihenfolge des Verbunds */
const akku = (i) => "A" + (i + 1);

/** Geräteplätze: Kurzform für die Kachel, Langform für den Untertitel. Ohne Obergrenze nur die Zahl; die Klammer nur mit Speicherverbund. */
function plaetze() {
  const n = S.geraete_einheiten ?? S.devices.length, max = S.geraete_max ?? null;
  const lang = max != null ? n + " von " + max + " Geräteplätzen belegt" : n + (n === 1 ? " Geräteplatz belegt" : " Geräteplätze belegt");
  return { n, max, voll: max != null && n >= max, kurz: max != null ? n + "/" + max : String(n), lang: lang + (S.geraete_verbund ? " (Speicherverbund zählt als 1)" : "") };
}

const tile = (href, ic, title, val, txt, pl) => '<a class="tile" href="' + href + '"><div class="th"><span class="tico">' + svg(ic, 24) + "</span><h2>" + title + "</h2>" + CHEV +
  '</div><div class="tbody"><div class="tval"><b' + (val === "–" ? ' class="na"' : "") + ">" + val + "</b><span>" + txt + "</span></div>" + (pl || "") + "</div></a>";

function pHome() {
  document.title = P().name;
  const miss = S.devices.filter((d) => d.enabled && !d.connected).length;
  const list = S.devices.length ? '<ul class="dlist">' + devSorted().map((d) => '<li><span class="dot ' + devState(d)[0] + '"></span><b>' + nb(d.title) + "</b>" + (isMaster(d) ? nlPill() : "") + '<span class="ms">' + unit(ms(d), "ms", 1) + "</span></li>").join("") + "</ul>" : '<div class="tbody"><span class="muted">Noch kein Gerät eingerichtet.</span></div>';
  const demo = S.systeme.filter((s) => sysModes(s.name).length).length;
  const t = totals(), L = latAll(), [ac, at, atx] = autoState();
  const hint = !pro() && (X.frei || P().pro_url) && localStorage.getItem("mbp.prohint.streifen") !== "aus" ? '<div class="strip">' + proRow("Netz, Autarkie, Energie und Ladestand auf einen Blick mit " + esc(P().pro_kuerzel),
    '<button class="ibtn x" id="hidehint" title="Hinweis ausblenden" aria-label="Hinweis ausblenden">' + XICON + "</button>") + "</div>" : "";
  const first = S.devices.length ? "" : firstBand(); // Erststart
  return '<div class="home">' + phead("Übersicht", "läuft seit " + dur(S.uptime_s)) + first + (pro() && X.strip ? X.strip() : hint) + '<div class="tiles">' +
    '<a class="tile tile--geraete" href="/geraete"><div class="th"><span class="tico">' + svg("dev", 24) + "</span><h2>Geräte</h2>" + CHEV + "</div>" + list +
    (miss ? '<div class="tbody end">' + pill("warn", miss + " nicht verbunden") + "</div>" : "") + "</a>" +
    tile("/systeme", "sys", "Systeme", nf(S.systeme.length), "Smarthome-Systeme" + (demo ? " · " + demo + " im Demo-Betrieb" : ""), demo ? pill("demo", "Demo") : "") +
    tile("/statistik", "stat", "Statistik", t.quote == null ? "–" : unit(t.quote, "%", 1), "Fehlerquote heute · " + (t.rate == null ? "–" : nf(t.rate)) + NNBSP + "Anfragen/min",
      t.quote > 5 ? pill("err", "Fehler") : t.quote > 1 ? pill("warn", "erhöht") : "") +
    X.tiles.map((f) => f()).join("") +
    tile("/latenz", "lat", "Latenz", L.mittel == null ? "–" : unit(L.mittel, "ms", 1), "Antwortzeit Mittel · Proxy " + (L.proxy > 0 ? "+" : "") + nf(L.proxy, 2) + NNBSP + "ms", L.mittel > LAT_WARN ? pill("warn", "langsam") : "") +
    tile("/automatik", "auto", "Automatik", at, atx, ac === "ok" ? "" : pill(ac, at)) +
    tile("/einstellungen", "set", "Einstellungen", plaetze().kurz, "Geräteplätze belegt") + "</div></div>";
}

/** Erststart: erst „Wer darf bedienen?“ (nur bei admin_nets = 127.0.0.1 und nicht über die Umgebung festgelegt), dann der Hinweis zum ersten Gerät. */
/** Text, wenn MBP_ADMIN_NETS festlegt, wer bedienen darf. */
const envNetze = (A) => 'Wer bedienen darf, ist über MBP_ADMIN_NETS festgelegt: <span class="mono">' + esc(A.netze.join(", ")) + "</span>.";
function firstBand() {
  const A = ADM(), vor = S.admin_vorschlag;
  if (!ro() && A.quelle !== "umgebung" && A.netze.length === 1 && A.netze[0] === "127.0.0.1" && localStorage.getItem("mbp.admin.nur_lokal") !== "1")
    return '<div class="band demo first" role="status">' + svg("info") + "<span><b>Wer darf die Steuerseite bedienen?</b> Ab Werk nur dieser Rechner." +
      (vor ? ' Vorschlag: alle Rechner in Deinem Netz <span class="mono">' + esc(vor) + "</span>." : " Weitere Netze trägst Du unter Einstellungen › Zugriff ein.") + '</span><div class="bb">' +
      (vor ? '<button class="btn pri" data-admin="nehmen">Netz erlauben</button>' : '<a class="btn pri" href="/einstellungen#zugriff">Netze eintragen</a>') + '<button class="btn" data-admin="lokal">Nur dieser Rechner</button></div></div>';
  return '<div class="band demo first" role="status">' + svg("info") + "<span>Noch keine Geräte eingetragen. Trag Dein erstes Gerät ein, dann leitet " + esc(P().name) + " die Anfragen weiter." +
    (A.quelle === "umgebung" ? '<small class="bsub">' + envNetze(A) + "</small>" : "") + '</span><a class="btn pri" href="/einstellungen#geraete">Gerät eintragen</a></div>';
}

function pDevices() {
  document.title = "Geräte · " + P().name;
  const rows = devSorted().map((d) => { const [c, t] = devState(d);
    return '<a class="drow" href="/geraete/' + d.id + '"><span class="dot ' + c + '"></span><span class="c-name"><b>' + nb(d.title) + '</b><span class="sub">' + nb(d.name) + " · " + (d.writable ? "beschreibbar" : "nur lesen") + "</span></span>" +
      '<span class="c-ip mono">' + esc(d.target) + '</span><span class="c-pill">' + pill(c, t) + '</span><span class="ms">' + unit(ms(d), "ms", 1) + "</span>" + CHEV + "</a>"; }).join("");
  return crumbs([["Übersicht", "/"], ["Geräte", "/geraete"]]) + phead("Geräte", S.devices.length + " Geräte") +
    (rows ? '<div class="rows">' + rows + "</div>" : card("Geräte", '<div class="empty">' + svg("dev", 32) + '<p>Noch kein Gerät eingerichtet.</p><a class="btn pri" href="/einstellungen">Gerät hinzufügen</a></div>'));
}

function notFound(what) {
  const dev = what === "Gerät", t = (dev ? "Gerät" : "Seite") + " nicht gefunden";
  document.title = t + " · " + P().name;
  return crumbs([["Übersicht", "/"]].concat(dev ? [["Geräte", "/geraete"]] : []).concat([["Nicht gefunden", ""]])) +
    phead(t, "Unter dieser Adresse gibt es " + (dev ? "kein Gerät." : "keine Seite.")) + (dev ? '<a class="btn" href="/geraete">Zur Geräteliste</a>' : '<a class="btn" href="/">Zur Übersicht</a>');
}

function devHead(d, sub, own) {
  const us = devUnits(d), u = us.length ? (us.length > 1 ? "Units " + us.join(", ") : "Unit " + us[0]) + " · " : "";
  const meta = own ? own : u + '<span class="mono">' + esc(d.target) + "</span> · " + (d.connected ? "verbunden seit " + ago(d.connected_since) : "nicht verbunden");
  const tabs = [["Status", "/geraete/" + d.id, !sub], ["Register", "/geraete/" + d.id + "/register", sub === "Register"]];
  X.devTabs.forEach((f) => f(d, sub, tabs));
  return crumbs([["Übersicht", "/"], ["Geräte", "/geraete"], [d.title, "/geraete/" + d.id, 1]].concat(sub ? [[sub, ""]] : [])) +
    phead(d.title, meta, '<a class="btn" href="/einstellungen#geraet-' + d.id + '">Einstellungen</a>') +
    '<nav class="subnav" aria-label="Gerät">' + tabs.map(([t, u, on]) => '<a href="' + u + '"' + (on ? ' aria-current="page"' : "") + ">" + t + "</a>").join("") + "</nav>";
}

function sysCard(d) {
  const ro = !d.writable, roAttr = ro ? ' aria-disabled="true" title="Gerät ist nur lesbar"' : "";
  const rows = S.systeme.map((s) => {
    const m = (d.modes || {})[s.name] || "normal", f = fbKey(d.fallback[s.name]), has = d.priority === s.name, n = (d.clients || []).filter((c) => c.system === s.name).length;
    return '<tr><td class="name"><b>' + esc(s.name) + '</b><span class="sub">' + (n ? n + " verbunden" : "ohne Verbindung") + "</span></td>" +
      '<td class="c-w"><label class="rad"' + roAttr + '><input type="radio" name="wr" value="' + esc(s.name) + '" data-wr' + (has ? " checked" : "") + (ro ? ' aria-disabled="true"' : "") + ' aria-label="Schreibrecht ' + esc(s.name) + '"><span class="mlab">Schreibrecht</span><span class="rc"></span>' + (has ? pill("ok", "schreibt") : "") + "</label></td>" +
      '<td class="c-m"><div class="seg" role="radiogroup" aria-label="Modus ' + esc(s.name) + '">' + MODES.map(([k, t]) => '<button role="radio" class="' + (m === k ? "on " + k : "") + '" aria-checked="' + (m === k) + '" tabindex="' + (m === k ? 0 : -1) + '" data-mode="' + k + '" data-sys="' + esc(s.name) + '">' + t + "</button>").join("") + "</div></td>" +
      '<td class="c-f"><select class="sm" data-fb="' + esc(s.name) + '" data-old="' + f + '" aria-label="Bei Ausfall ' + esc(s.name) + '">' + FB.map(([k, t]) => '<option value="' + k + '"' + (f === k ? " selected" : "") + ">" + t + "</option>").join("") + "</select></td></tr>";
  }).join("");
  const note = ro ? '<p class="note muted">Gerät ist nur lesbar. Freigabe unter <a href="/einstellungen#geraet-' + d.id + '">Einstellungen</a>.</p>'
    : d.priority_migrated ? '<p class="note">Bisher hatten alle Systeme Schreibrecht. Ab Version 2.0 darf je Gerät höchstens ein System schreiben, damit nie zwei Systeme gleichzeitig dasselbe Gerät steuern. Das Schreibrecht steht deshalb jetzt auf „kein System“. Wähle oben das System, das schreiben soll.</p>'
    : d.priority === "keiner" ? '<p class="note muted">Derzeit hat kein System Schreibrecht.</p>' : "";
  return card("Systeme", rows ? '<div class="tw"><table class="systab"><thead><tr><th>System</th><th>Schreibrecht hat</th><th>Modus</th><th>bei Ausfall</th></tr></thead><tbody>' + rows + "</tbody></table></div>" + note
    : '<div class="empty">' + svg("sys", 32) + '<p>Noch kein System eingetragen.</p><a class="btn pri" href="/einstellungen#systeme">System eintragen</a></div>', "", ' id="systeme"');
}

function pDevice(d) {
  document.title = d.title + " · " + P().name;
  const lat = d.latency_ms || {}, t = devState(d)[1];
  const kv = '<div class="kv"><div' + (d.connected ? "" : ' class="alarm"') + "><b>" + esc(t) + "</b><span>Verbindung</span></div>" +
    "<div><b>" + unit(ms(d), "ms", 1) + "</b><span>Antwortzeit Median</span></div>" +
    "<div><b>" + nf(d.client_requests) + "</b><span>Anfragen · " + nf(d.cache_hits) + " aus dem Zwischenspeicher</span></div>" +
    "<div" + (d.errors ? ' class="alarm"' : "") + "><b>" + nf(d.errors) + "</b><span>Fehler · " + nf(d.disconnects) + " Abbrüche</span></div></div>" +
    (d.last_error ? '<p class="note muted">Letzter Fehler: <span class="mono">' + esc(d.last_error) + "</span></p>" : "") +
    (lat.zusatz_proxy_ms != null ? '<p class="note muted">Zusatz durch den Proxy: ' + nf(lat.zusatz_proxy_ms, 2) + NNBSP + "ms</p>" : "");
  let betrieb = '<div class="row"><label class="tline"><span class="tgl"><input type="checkbox" data-act="aktiv"' + (d.enabled ? " checked" : "") + '><span></span></span>Geräteverbindung aktiv</label></div>' +
    '<div class="row"><button class="btn" data-act="neuverbinden">Neu verbinden</button><button class="btn" data-act="cache">Zwischenspeicher leeren</button></div>';
  const m = d.hauptschalter;
  if (m) {
    const on = m.stand === true, off = m.stand === false, free = m.freigegeben && S.schalter.wirksam === "ein" && d.connected, dis = free ? "" : ' aria-disabled="true"';
    betrieb += '<div class="sec"><h3 class="h3">Haupt / Standby</h3><div class="row"><div class="seg big" role="group" aria-label="Haupt oder Standby">' +
      '<button class="' + (on ? "on std-ein" : "") + '" data-main="1" aria-pressed="' + on + '"' + dis + ">Haupt</button>" +
      '<button class="' + (off ? "on std-aus" : "") + '" data-main="0" aria-pressed="' + off + '"' + dis + ">" + esc(m.aus_label || "Standby") + "</button></div>" +
      '<span class="muted">' + (m.stand == null ? "Zustand unbekannt" : on ? "Haupt" : esc(m.aus_label || "Standby")) + "</span></div>" +
      '<p class="note muted">' + (!m.freigegeben ? "Gesperrt: Freigabe in den Einstellungen nötig." : S.schalter.wirksam !== "ein" ? "Gesperrt: Automatik steht nicht auf Ein." : !d.connected ? "Gesperrt: Gerät nicht verbunden." : "Schaltet das Gerät per Modbus.") + "</p></div>";
  }
  const wr = (d.last_writes || []).slice().reverse().slice(0, 10).map((w) => '<tr><td class="nowrap mono">' + esc(String(w.t || "").slice(11)) + "</td><td>" + esc(w.system) + '</td><td class="mono">' + esc(w.unit + "/" + w.addr + " = " + (w.values || []).join(", ")) + "</td><td>" + esc(w.result) + "</td></tr>").join("");
  return devHead(d) + '<div class="cards">' + card("Zustand", kv) + card("Betrieb", betrieb) + sysCard(d) +
    (isMaster(d) ? chargeCard(d) : "") +
    card("Letzte Schreibzugriffe", wr ? '<div class="tw"><table><thead><tr><th>Zeit</th><th>System</th><th>Register</th><th>Ergebnis</th></tr></thead><tbody>' + wr + "</tbody></table></div>" : '<div class="empty"><p>Noch keine Schreibzugriffe.</p></div>') + "</div>";
}

// Netzladung (Basis: von Hand; Automatik nur mit Pro)
function chargeCard(d) {
  const n = NL(), sys = nlSystem(d), k = n.kontrolle || { art: "niemand" };
  const meta = sys ? "Start/Ende von Hand: hier oder über " + esc(sys) + "-Schalter" : "Start/Ende nur von Hand";
  const ctl = k.art === "system" ? '<span class="warn-t">Kontrolle: ' + esc(k.system) + "</span>" : k.art === "automatik" ? '<span class="warn-t">Kontrolle: Automatik</span>' : '<span class="muted">Kontrolle: niemand</span>';
  const off = S.schalter.wirksam !== "ein";
  const why = n.nur_lesen ? "Testinstanz: Schreiben ist abgeschaltet" : off ? "Schreibzugriffe sind gesperrt" : !d.writable ? d.title + " ist in den Einstellungen nicht beschreibbar" : !d.connected ? "Gerät nicht verbunden" : "";
  const dis = why ? ' aria-disabled="true" title="' + esc(why) + '"' + (off || n.nur_lesen ? ' aria-describedby="nlwhy"' : "") : "";
  const running = n.aktiv || k.art === "system";
  const names = n.speicher.map((s) => esc(s.replace(/^SAX-/, "")));
  let hand = '<div class="row"><label for="nlkw" class="muted">Leistung für den Verbund</label><input id="nlkw" type="range" min="' + n.kw_min + '" max="' + n.kw_max + '" step="0.1" value="' + kwSel + '"' + (n.aktiv ? " disabled" : "") +
    ' aria-valuetext="' + esc(kwTxt(kwSel)) + '"><span class="kwv" id="nlv">' + kwTxt(kwSel) + '</span></div><p class="meta" id="nlj">= ' + kwTxt(kwSel / n.speicher.length) + " je Speicher</p>" +
    '<div class="row">' + (n.aktiv ? "" : '<button class="btn pri" data-nl="start"' + dis + ">Netzladung starten</button>" + '<button class="btn pri" data-nl="voll"' + dis + ">Vollladung</button>") +
    (running ? '<button class="btn danger" data-nl="stop"' + (n.nur_lesen ? dis : "") + ">Netzladung beenden</button>" : "") + "</div>" +
    (off && !n.nur_lesen ? '<p class="meta" id="nlwhy">Starten ist erst wieder möglich, wenn Schreiben erlaubt ist. <a href="/automatik">Schreiben ändern</a></p>' : "") +
    (n.nur_lesen ? '<p class="meta" id="nlwhy">Testinstanz: Diese Instanz schreibt nichts an die Geräte.</p>' : "");
  if (n.aktiv) hand += '<div class="soc">' + n.speicher.map((s, i) => { const v = n.soc && n.soc[s];
    return '<span class="mono" title="' + esc(s) + '">' + akku(i) + '</span><span class="t" role="img" aria-label="Ladestand ' + esc(s) + " " + (v == null ? "unbekannt" : v + " %") + '"><i style="width:' + (v || 0) + '%"></i></span><span class="mono">' + (v == null ? "–" : nf(v) + NNBSP + "%") + "</span>"; }).join("") + "</div>" +
    '<p class="meta">noch höchstens ' + dur(n.rest_s) + " · " + nf(n.heartbeats) + " Heartbeats · Rohwert " + nf(n.rohwert) + "</p>";
  const cal = Object.entries(n.kalibrierung || {}).filter(([, c]) => c.laeuft);
  if (cal.length) hand += '<div class="row">' + cal.map(([s, c]) => pill("warn", s + ": Kalibrierung läuft · " + c.richtung + " mit 1000" + NNBSP + "W seit " + ago(c.seit))).join("") + "</div>";
  hand += '<p class="meta">Endet bei 100' + NNBSP + "% an " + joinAnd(names) + ", nach 6" + NNBSP + "h, bei Entladung oder von Hand." + (n.letztes_ende && !n.aktiv ? " Zuletzt beendet " + esc(n.letztes_ende) + "." : "") + "</p>" +
    '<details id="nl-info"><summary>So funktioniert die Netzladung</summary><div class="dc"><p class="note">Nur Laden, höchstens ' + kwTxt(n.kw_max) + " für den Verbund. Der Proxy schreibt an " + esc(n.master) +
    ": 40051 = 1 (Sollwert-Betrieb), 40050 = 120 (Timeout in Sekunden) und 40049 = Leistungsvorgabe. Alle 30" + NNBSP + "s schreibt er die Leistung neu, damit der Timeout nicht abläuft. Er beendet die Ladung bei 100" + NNBSP +
    "% an allen Speichern, nach 6" + NNBSP + "h, wenn die Speicher statt zu laden entladen, oder von Hand. Fällt der Proxy aus, kehren die Speicher nach 120" + NNBSP + "s von selbst zur Smartmeter-Regelung zurück. Nach einem Neustart ist die Netzladung immer aus. Während sie läuft, weist der Proxy Schreibbefehle anderer Systeme auf 40049 bis 40051 ab.</p>" +
    '<p class="note">„Vollladung“ lädt alle Speicher mit der eingestellten Leistung auf 100' + NNBSP + "% und setzt damit den oberen Kalibrierpunkt. Den unteren Punkt setzt nur die automatische Kalibrierung des Speichers. Lädt oder entlädt ein Speicher 10" + NNBSP + "min lang mit genau 1000" + NNBSP + "W, zeigt die Karte „Kalibrierung läuft“ an (nur Anzeige, aus Register 40029).</p></div></details>";
  const auto = '<div class="nlauto"><h3 class="h3">Automatik ' + proMark() + "</h3>" + (pro() ? '<p class="note muted">Zeitplan, Regeln und Auto-Start folgen.</p>' : proRow("Netzladung nach Zeitplan und Regeln automatisch starten")) + "</div>";
  return card("Netzladung", '<div class="meta">' + meta + "</div><p class=\"nlctl\">" + ctl + "</p>" + hand + auto, n.aktiv ? nlPill() : running ? pill("live", "lädt") : pill("off", "aus"), ' id="netzladung"');
}

function pRegisters(d) {
  document.title = "Register · " + d.title + " · " + P().name;
  const q = regQuery.toLowerCase();
  const writable = (r) => (d.write_rules || []).some((w) => (w.unit == null || w.unit === r.unit) && r.addr >= w.address && r.addr < w.address + w.count);
  const rows = (d.registers || []).filter((r) => !q || (r.name + " " + r.text + " " + r.addr).toLowerCase().includes(q)).map((r) =>
    '<tr><td class="name"><b>' + esc(r.name) + "</b>" + (writable(r) && d.writable ? ' <svg class="pen" width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.5" role="img" aria-label="schreibbar"><path d="M8 1.5 10.5 4 4 10.5H1.5V8z"/></svg>' : "") +
    '</td><td class="mono nowrap">' + esc(r.unit) + " / " + esc(r.addr) + (r.n > 1 ? "–" + (r.addr + r.n - 1) : "") + '</td><td class="mono nowrap">FC' + esc(r.fc) + " · " + esc(r.typ) + "</td>" +
    '<td><span class="clamp" title="' + esc(r.text) + '">' + esc(r.text) + "</span>" + (r.link ? ' <a class="ext" href="' + esc(r.link) + '" target="_blank" rel="noopener" title="Quelle öffnen" aria-label="Quelle öffnen">' + EXT + "</a>" : "") + "</td></tr>").join("");
  const docs = (d.docs || []).map((x) => '<li><a href="' + esc(x.link) + '" target="_blank" rel="noopener">' + esc(x.titel) + "</a></li>").join("");
  const u0 = devUnits(d)[0] || 1;
  const reader = '<div class="row" data-nomorph><label class="fl">Unit<input class="num" id="rl-u" value="' + esc(u0) + '" inputmode="numeric"></label><label class="fl">Register<input class="num" id="rl-a" inputmode="numeric"></label>' +
    '<label class="fl">Anzahl<input class="num" id="rl-n" value="1" inputmode="numeric"></label><label class="fl">FC<select id="rl-f"><option>3</option><option>4</option></select></label><button class="btn" data-act="lesen">Lesen</button></div><div id="rl-out" class="mono" aria-live="polite" data-nomorph></div>';
  return devHead(d, "Register") + '<div class="cards">' +
    card("Registerliste", '<div class="row" data-nomorph><input type="search" id="rq" placeholder="Register suchen" aria-label="Register suchen" value="' + esc(regQuery) + '"></div>' +
      (rows ? '<div class="tw"><table><thead><tr><th>Name</th><th>Unit / Register</th><th>Typ</th><th>Erklärung</th></tr></thead><tbody>' + rows + "</tbody></table></div>" : '<div class="empty"><p>Kein Register gefunden.</p></div>')) +
    card("Register lesen", '<p class="note muted">Liest einmal über den Proxy, nur FC3 und FC4, höchstens 16 Register.</p>' + reader) +
    (docs ? card("Weitere Unterlagen", '<ul class="note">' + docs + "</ul>") : "") + "</div>";
}

function pSystems() {
  document.title = "Systeme · " + P().name;
  const rows = S.systeme.map((s) => {
    const n = S.devices.reduce((a, d) => a + (d.clients || []).filter((c) => c.system === s.name).length, 0), x = sysModes(s.name);
    const links = devSorted().map((d) => '<a href="/geraete/' + d.id + '#systeme">' + nb(d.name) + "</a>").join(" ");
    return '<tr><td class="name"><b>' + esc(s.name) + '</b></td><td class="mono"><span class="mlab">IP</span>' + esc((s.ips || []).join(", ")) + "</td><td>" + (n ? pill("ok", n + " Verbindung" + (n > 1 ? "en" : "")) : '<span class="muted">ohne Verbindung</span>') +
      (x.length ? " " + pill("demo", "Demo/Getrennt bei " + x.length + " Gerät" + (x.length > 1 ? "en" : "")) : "") + '</td><td class="links"><span class="mlab">Geräte</span>' + links + "</td></tr>";
  }).join("");
  return crumbs([["Übersicht", "/"], ["Systeme", "/systeme"]]) + phead("Systeme", S.systeme.length + " Smarthome-Systeme · Modus und Schreibrecht je Gerät") +
    card("Systemliste", rows ? '<div class="tw"><table class="slist"><thead><tr><th>Name</th><th>IP</th><th>Zustand</th><th>Geräte</th></tr></thead><tbody>' + rows + "</tbody></table></div>" +
      '<p class="note muted">Namen und IPs ändern unter <a href="/einstellungen#systeme">Einstellungen</a>.</p>'
      : '<div class="empty">' + svg("sys", 32) + '<p>Noch kein System eingetragen.</p><a class="btn pri" href="/einstellungen#systeme">System eintragen</a></div>');
}

// ---- Version in der Kopfzeile -------------------------------------------
// "2.0.0-beta.1" -> ["2.0.0", "Beta 1"]; ohne Zusatz ist der zweite Teil leer
const verTeile = (v) => { const [a, b = ""] = String(v || "").split(/-(.*)/); return [a, b ? b.charAt(0).toUpperCase() + b.slice(1).replace(/\./g, " ") : ""]; };
const verHtml = (wort, v) => { const [n, z] = verTeile(v); return '<span class="v"><span class="w">' + wort + " </span>" + esc(n) + (z ? ' <i class="vbeta">' + esc(z) + "</i>" : "") + "</span>"; };
// window.MBPC_VERSION setzt der ModBusProxy Client auf jeder Seite
const verKopf = () => verHtml("Version", P().version) + (window.MBPC_VERSION ? verHtml("Client", window.MBPC_VERSION).replace('class="v"', 'class="v c"') : "");

// ---- Hinweis auf eine neue Version, nur Windows-Apps ---------------------
// In der MBP-App P().neu = { version, url }; der ModBusProxy Client setzt window.MBPC_NEU = { version, url }
function neuPille() {
  const c = window.MBPC_NEU, n = window.MBPC_VERSION ? c : P().neu, a = $("#neu"); a.hidden = !n; if (!n) return;
  const v = verTeile(n.version).filter(Boolean).join(" "), lang = "Neue " + (c ? "Client-Version " : "Version ") + v + " verfügbar";
  a.href = n.url; a.title = lang; a.setAttribute("aria-label", lang + ", öffnet die Produktseite im Browser");
  a.innerHTML = '<svg width="14" height="14" viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M10 16V4M5 9l5-5 5 5"/></svg><span class="nl">' + esc(lang).replace("Client-", "Client\u2011") + '</span><span class="ns">Neu: ' + (c ? "Client " : "") + esc(v) + "</span>";
}

// ---- Statistik: eine Zeile je Gerät -------------------------------------
const statOpen = new Set();
const SART = [["timeout", "Keine Antwort (Timeout)"], ["reset", "Vom Gerät getrennt (Reset)"], ["nicht_verbunden", "Gerät nicht verbunden"], ["exception", "Vom Gerät abgelehnt (Exception)"], ["sonstige", "Sonstige Fehler"]];
// Summen je Gerät. Zeilen mit Unit "alle" enthalten nur Verbindungsabbrüche und zählen beim Gerät mit
function statGer() {
  const m = new Map(), leer = (name) => ({ name, anfragen: 0, fehler: 0, rate: 0, abbrueche: 0, timeout: 0, reset: 0, nicht_verbunden: 0, exception: 0, units: [] });
  for (const d of devSorted()) m.set(d.name, leer(d.name)); // auch Geräte ohne Anfragen
  for (const x of S.statistik || []) {
    let g = m.get(x.geraet);
    if (!g) { if (!x.anfragen && !x.abbrueche) continue; m.set(x.geraet, g = leer(x.geraet)); } // heute entferntes Gerät
    g.anfragen += x.anfragen; g.fehler += x.fehler; g.rate += x.je_min_stunde || 0; g.abbrueche += x.abbrueche;
    for (const k of ["timeout", "reset", "nicht_verbunden", "exception"]) g[k] += x[k] || 0;
    if (x.anfragen) g.units.push(x);
  }
  for (const g of m.values()) { g.quote = g.anfragen ? 100 * g.fehler / g.anfragen : null; g.sonstige = Math.max(0, g.fehler - g.timeout - g.reset - g.nicht_verbunden - g.exception); g.units.sort((a, b) => b.anfragen - a.anfragen); }
  return [...m.values()];
}
// optionales Feld unit_namen am Gerät, z. B. { "64": "Schalter und Ladezustand" }; ohne Eintrag bleibt es bei "Unit 64"
const unitName = (name, u) => { const d = S.devices.find((x) => x.name === name), t = d && d.unit_namen && d.unit_namen[u]; return t ? '<span class="un">' + esc(t) + "</span>" : ""; };
const quoteZelle = (q, lab) => '<td class="r ' + (q > 5 ? "q-err" : q > 1 ? "q-warn" : "") + '">' + (lab ? '<span class="slab">Fehlerquote </span>' : "") + (q == null ? "–" : nf(q, 2) + NNBSP + "%") + "</td>";
function statCard() {
  const rows = statGer().map((g, i) => {
    const auf = statOpen.has(g.name), id = "sd-" + i, arten = SART.filter(([k]) => g[k]);
    let h = '<tr class="sg"><td class="name"><button type="button" class="sexp" data-so="' + esc(g.name) + '" aria-expanded="' + auf + '" aria-controls="' + id + '"><b>' + nb(g.name) + '</b></button></td><td class="r"><span class="slab">Anfragen </span>' + nf(g.anfragen) + '</td><td class="r w">' + nf(g.rate, 1) + '</td><td class="r w">' + nf(g.fehler) + "</td>" + quoteZelle(g.quote, true) + '<td class="r w">' + nf(g.abbrueche) + "</td></tr>";
    h += '<tr class="sdet" id="' + id + '"' + (auf ? "" : " hidden") + '><td colspan="6"><div class="sdin">' +
      '<dl class="sdl nurschmal"><dt>Anfragen je Minute</dt><dd>' + nf(g.rate, 1) + "</dd><dt>Fehler</dt><dd>" + nf(g.fehler) + "</dd><dt>Verbindungsabbrüche</dt><dd>" + nf(g.abbrueche) + "</dd></dl>" +
      "<div><h3>Fehler nach Art</h3>" + (arten.length ? '<dl class="sdl">' + arten.map(([k, t]) => "<dt>" + t + "</dt><dd>" + nf(g[k]) + "</dd>").join("") + "</dl>" : '<p class="muted">' + (g.anfragen ? "Heute keine Fehler." : "Heute noch keine Anfragen.") + "</p>") + "</div>" +
      (g.units.length > 1 ? '<div><h3>Aufteilung nach Unit</h3><table class="sut"><thead><tr><th>Unit</th><th class="r">Anfragen</th><th class="r">Fehler</th><th class="r">Fehlerquote</th></tr></thead><tbody>' +
        g.units.map((x) => "<tr><td><span class=\"nowrap\">Unit " + esc(x.unit) + "</span>" + unitName(g.name, x.unit) + '</td><td class="r">' + nf(x.anfragen) + '</td><td class="r">' + nf(x.fehler) + "</td>" + quoteZelle(x.fehlerquote_pct) + "</tr>").join("") +
        '</tbody></table><p class="muted">Über eine Adresse sind oft mehrere Teilgeräte erreichbar. Jedes hat eine eigene Nummer, die Unit.</p></div>' : "") + "</div></td></tr>";
    return h;
  }).join("");
  return card("Je Gerät", rows ? '<div class="tw"><table class="stg"><thead><tr><th>Gerät</th><th class="r">Anfragen</th><th class="r w">je Minute</th><th class="r w">Fehler</th><th class="r">Fehlerquote</th><th class="r w">Abbrüche</th></tr></thead><tbody>' + rows + "</tbody></table></div>"
    : '<div class="empty">' + svg("stat", 32) + "<p>Noch kein Gerät eingerichtet.</p></div>");
}

function pStats() {
  document.title = "Statistik · " + P().name;
  const t = totals(), st = S.statistik || [];
  const kv = '<div class="kv"><div><b>' + (t.rate == null ? "–" : nf(t.rate)) + "</b><span>Anfragen/min (diese Stunde)</span></div><div" + (t.quote > 5 ? ' class="alarm"' : "") + "><b>" + unit(t.quote, "%", 2) + "</b><span>Fehlerquote heute</span></div>" +
    "<div><b>" + nf(t.req) + "</b><span>Anfragen heute</span></div><div><b>" + nf(st.reduce((s, x) => s + x.abbrueche, 0)) + "</b><span>Verbindungsabbrüche</span></div></div>";
  const names = [...new Set(statGer().map((g) => g.name))];
  const chips = names.length < 2 ? "" : '<div class="chips" role="group" aria-label="Gerät filtern">' + ["alle"].concat(names).map((n) => '<button class="chip" data-sf="' + esc(n) + '" aria-pressed="' + (statFilter === n) + '">' + (n === "alle" ? "Alle" : nb(n)) + "</button>").join("") + "</div>";
  const fails = (S.ausfaelle || []).filter((f) => statFilter === "alle" || f.geraet === statFilter).map((f) => '<tr><td class="nowrap mono">' + esc(String(f.zeit).slice(11, 19)) + "</td><td>" + nb(f.geraet) + "</td><td>" + esc(f.art) + '</td><td class="mono">' + esc(f.register) + "</td><td>" + esc(f.client) + '</td><td><span class="clamp">' + esc(f.detail) + "</span></td></tr>").join("");
  const today = new Date().toLocaleDateString("sv-SE");
  return crumbs([["Übersicht", "/"], ["Statistik", "/statistik"]]) + phead("Statistik", "heute", '<a class="btn" href="/api/export?art=stunden&amp;tag=' + today + '">CSV Stunden</a><a class="btn" href="/api/export?art=ausfaelle&amp;tag=' + today + '">CSV Ausfälle</a>') +
    '<div class="cards">' + card("Kennzahlen", kv) +
    statCard() +
    card("Letzte Ausfälle", chips + (fails ? '<div class="tw"><table><thead><tr><th>Zeit</th><th>Gerät</th><th>Art</th><th>Register</th><th>Client</th><th>Detail</th></tr></thead><tbody>' + fails + "</tbody></table></div>" : '<div class="empty"><p>Keine Ausfälle.</p></div>')) + "</div>";
}

function spark(d) {
  const v = hist[d.id] || [];
  if (v.length < 2) return '<div class="empty"><p>Der Verlauf entsteht, solange die Seite offen ist.</p></div>';
  const vals = v.map((x) => x[1]), W = 600, H = 120, mx = Math.max(...vals), thr = mx >= 250,
    // unter 250 ms endet die Achse bei 50, 100, 150, 200 oder 250 ms, damit wenige ms Schwankung nicht wie ein Problem aussehen; Schwellenlinie erst ab 250 ms
    top = thr ? Math.max(LAT_WARN * 1.15, mx) : [50, 100, 150, 200, 250].find((s) => s >= mx), x = (i) => W * i / (v.length - 1), y = (val) => H - 18 - (H - 26) * val / top;
  const pts = vals.map((val, i) => x(i).toFixed(1) + "," + y(val).toFixed(1)).join(" ");
  const mean = vals.reduce((a, b) => a + b, 0) / vals.length, mins = Math.max(1, Math.round((v[v.length - 1][0] - v[0][0]) / 60));
  const label = "Antwortzeit " + d.title + ", letzte " + mins + " min: Mittel " + nf(mean, 1) + " ms, höchstens " + nf(mx, 1) + " ms";
  const tab = v.slice(-20).reverse().map(([t, val]) => '<tr><td class="mono">' + new Date(t * 1000).toLocaleTimeString("de-AT") + '</td><td class="r">' + nf(val, 1) + NNBSP + "ms</td></tr>").join("");
  // Grafik waagrecht gedehnt, Achsentext als HTML darüber, damit die Schrift nie verzerrt
  const ty = (px) => ' style="top:' + px.toFixed(1) + 'px"';
  return '<div class="spark" role="img" aria-label="' + esc(label) + '"><svg viewBox="0 0 ' + W + " " + H + '" preserveAspectRatio="none" aria-hidden="true"><line class="ax" x1="0" y1="' + (H - 18) + '" x2="' + W + '" y2="' + (H - 18) + '"/>' +
    (thr ? '<line class="thr" x1="0" x2="' + W + '" y1="' + y(LAT_WARN) + '" y2="' + y(LAT_WARN) + '"/>' : "") + '<polygon class="ar" points="0,' + (H - 18) + " " + pts + " " + x(v.length - 1) + "," + (H - 18) + '"/><polyline class="ln" points="' + pts + '"/></svg>' +
    '<span class="sy"' + ty(0) + ">" + nf(top) + NNBSP + 'ms</span><span class="sy"' + ty(H - 26) + '>0' + NNBSP + 'ms</span>' + (thr ? '<span class="sx"' + ty(y(LAT_WARN) - 18) + ">Schwelle " + nf(LAT_WARN) + NNBSP + "ms</span>" : "") + '<span class="sx"' + ty(H - 16) + ">jetzt</span></div>" +
    '<details id="lt-' + d.id + '"><summary>Werte als Tabelle</summary><div class="dc"><div class="tw"><table><thead><tr><th>Zeit</th><th class="r">Median</th></tr></thead><tbody>' + tab + "</tbody></table></div></div></details>";
}
function pLatency() {
  document.title = "Latenz · " + P().name;
  const L = latAll();
  const kv = '<div class="kv"><div><b>' + unit(L.mittel, "ms", 1) + "</b><span>Mittel</span></div><div><b>" + unit(L.p95, "ms", 1) + "</b><span>P95</span></div><div><b>" + unit(L.max, "ms", 1) + "</b><span>Max</span></div><div><b>" + unit(L.proxy, "ms", 2) + "</b><span>Zusatz durch den Proxy</span></div></div>";
  return crumbs([["Übersicht", "/"], ["Latenz", "/latenz"]]) + phead("Latenz", "letzte 500 Anfragen je Gerät · Verlauf seit dem Öffnen der Seite") + '<div class="cards">' + card("Alle Geräte", kv) +
    devSorted().map((d) => { const l = d.latency_ms || {}, g = l.gesamt_geraet || {};
      const m = (v, d) => v == null || isNaN(v) ? "–" : nf(v, d) + NNBSP + "ms";
      return card(nb(d.title), '<div class="meta">Median ' + m(g.median, 1) + " · P95 " + m(g.p95, 1) + " · Warten " + m(l.warten && l.warten.median, 1) + " · Proxy " + (l.zusatz_proxy_ms == null ? "–" : "+" + m(l.zusatz_proxy_ms, 2)) + " · Warnung ab " + nf(LAT_WARN) + NNBSP + "ms</div>" + spark(d)); }).join("") + "</div>";
}

function pAuto() {
  document.title = "Automatik · " + P().name;
  const w = S.schalter.wirksam;
  const segb = (k, t) => '<button class="' + (w === k ? "on a-" + k : "") + '" aria-pressed="' + (w === k) + '" data-sw="' + k + '">' + t + "</button>";
  const chips = [[15, "15 min"], [60, "1 h"], [240, "4 h"]].map(([m, t]) => '<button class="chip" aria-pressed="' + (!!pauseSet && pauseSet.m === m && pauseSet.bis === S.schalter.bis) + '" data-pm="' + m + '">' + t + "</button>").join("");
  const expl = w === "ein" ? "Schreibzugriffe aus den Smarthome-Systemen gehen an die Geräte, wenn das System Schreibrecht hat und das Register freigegeben ist." : w === "aus" ? "Alle Schreibzugriffe werden abgewiesen. Lesen läuft weiter." : "Schreibzugriffe sind gesperrt, bis die Pause endet. Lesen läuft weiter.";
  return crumbs([["Übersicht", "/"], ["Automatik", "/automatik"]]) + phead("Automatik", "Schreibzugriffe für alle Geräte") +
    card("Schreibzugriffe", '<div class="row"><div class="seg big" role="group" aria-label="Schreibzugriffe">' + segb("ein", "Ein") + segb("aus", "Aus") + segb("pause", "Pause") + "</div>" +
      (w === "pause" ? '<span class="muted">noch ' + restMin() + NNBSP + "min</span>" : "") + "</div>" + (w === "pause" ? '<div class="chips" role="group" aria-label="Dauer der Pause ändern">' + chips + "</div>" : '<p class="meta">Pause dauert ' + (pauseMin < 60 ? pauseMin + NNBSP + "min" : pauseMin / 60 + NNBSP + "h") + ", die Dauer lässt sich während der Pause ändern.</p>") + '<p class="note">' + expl + "</p>");
}

/** Datenschutz (Abschnitt MBP, wörtlich; die Passage zur Nutzungsstatistik steht nur in NOTICE). [Windows] nur bei nutzungsstatistik.art = windows und eingebauter Update-Prüfung, weitere Abschnitte kommen aus der Erweiterung (X.dse). */
const DSE_LOKAL = "<p><b>Lokal gespeichert.</b> Geräte, Einstellungen, Schalter, Statistik und Protokoll speichert ModBusProxy nur in seinem Datenordner. Im Docker-Container ist das <code>/config</code>, in der Windows-App <code>%APPDATA%\\MBP</code>. ModBusProxy verbindet sich mit Deinen Geräten und Smarthome-Systemen nur in Deinem Netz. Der Entwickler erhält diese Daten nicht.</p>", DSE_WIN = "<p><b>Update-Prüfung.</b> Beim Start und danach höchstens einmal am Tag lädt die Windows-App vom Server des Entwicklers software.solutions.foryou.at eine kleine Datei mit der aktuellen Versionsnummer. Dabei sieht der Server Deine IP-Adresse, den Zeitpunkt und die Programmkennung <code>ModBusProxy/&lt;Version&gt;</code>. Bei dieser Prüfung wird keine Kennung der Installation, des Geräts oder des Nutzers gesendet. Das Zugriffsprotokoll wird nach ca. 31 Tagen gelöscht. Ist eine neuere Version verfügbar, zeigt die App neben der Versionsanzeige einen Hinweis mit Link zur Produktseite. Die App lädt und installiert dabei nichts.</p><ul><li><i>Rechtsgrundlage:</i> Unser berechtigtes Interesse, Dich auf sichere und aktuelle Versionen hinzuweisen (Art. 6 Abs. 1 lit. f DSGVO).</li><li><i>Abschalten:</i> In den Einstellungen unter „Zugriff“ „Nach neuen Versionen suchen“ ausschalten. Die App fragt dann nicht mehr nach und lässt sich weiter verwenden.</li></ul>", DSE_RECHTE = "<p><b>Deine Rechte.</b> Du hast das Recht auf Auskunft, Berichtigung, Löschung, Einschränkung und Widerspruch sowie das Recht auf Beschwerde bei der Datenschutzbehörde. Kontakt: siehe Impressum auf software.solutions.foryou.at.</p>";
const DSE_MD = "<p><b>Moduldaten.</b> Wählst Du „Modulliste jetzt von der CEC laden“ oder schaltest Du die automatische Aktualisierung ein, lädt ModBusProxy die Modulliste direkt von der California Energy Commission (USA). Dabei sieht deren Server Deine IP-Adresse. Andere Daten sendet ModBusProxy dabei nicht. Es gilt die Datenschutzerklärung dieser Stelle. Importierst Du die Datei selbst, geht nichts ins Internet.</p>";
// Absatz „Update-Prüfung“ zeigen: Die Windows-App fragt nach neuen Versionen (abschaltbar), Docker fragt nie.
const UPDATE_PRUEFUNG = true;
function pInfo() {
  document.title = "Info · " + P().name;
  const kv = (k, v) => "<dt>" + k + "</dt><dd>" + v + "</dd>";
  return crumbs([["Übersicht", "/"], ["Info", "/info"]]) + phead("Info", esc(P().name) + " · Version " + esc(verTeile(P().version).filter(Boolean).join(" "))) + '<div class="cards">' +
    card("Programm", '<dl class="info">' + kv("Name", esc(P().name) + " (" + esc(P().kuerzel) + ")") + kv("Version", esc(verTeile(P().version).filter(Boolean).join(" "))) + kv("Ausgabe", pro() ? "Pro" : "Frei") +
      kv("Lizenz", P().lizenz ? esc(P().lizenz) : "Quelltext offen unter PolyForm Shield 1.0.0. Das ist keine Open-Source-Lizenz.") +
      kv("Drittlizenzen", "Die Lizenzen der verwendeten Bibliotheken stehen in der Datei THIRD-PARTY-NOTICES. Sie liegt dem Programm bei.") + "</dl>" +
      '<details class="hinw"><summary class="btn">Hinweise</summary><pre class="notice">' + esc(NOTICE_TXT) + "</pre></details>") +
    card("Datenschutz", '<div class="dse">' + DSE_LOKAL + (UPDATE_PRUEFUNG && NST().art === "windows" ? DSE_WIN : "") + DSE_MD + (X.dse ? X.dse() : "") + DSE_RECHTE + "</div>", "", ' id="datenschutz"') + "</div>";
}

function pSettings() {
  document.title = "Einstellungen · " + P().name;
  const pl = plaetze(), full = pl.voll, smax = S.systeme_max, sfull = smax != null && S.systeme.length >= smax;
  const add = '<button class="btn" id="addbtn"' + (full ? ' aria-disabled="true" aria-describedby="limit"' : "") + '><svg width="14" height="14" viewBox="0 0 14 14" stroke="currentColor" stroke-width="1.5" aria-hidden="true"><path d="M7 2v10M2 7h10"/></svg>Gerät hinzufügen</button>';
  const hint = full ? '<div id="limit">' + proRow("Alle " + pl.max + " Geräteplätze sind belegt. Mit Pro gibt es keine Grenze.") + "</div>" : "";
  const devs = devSorted().map((d) => {
    const rules = (d.write_rules || []).map((w) => '<li><span class="mono">' + esc((w.unit == null ? "alle" : w.unit) + " / " + w.address + (w.count > 1 ? "–" + (w.address + w.count - 1) : "")) + "</span> " + esc(w.note || "") + "</li>").join("");
    return '<section class="card dset" id="geraet-' + d.id + '" data-dev="' + esc(d.name) + '"><div class="chead"><h2>' + nb(d.title) + '</h2><span class="muted">' + nb(d.name) + "</span></div>" +
      '<div class="cols"><div><label class="fld">Name<input data-k="title" value="' + esc(d.title) + '" maxlength="40" required></label>' +
      '<label class="fld">IP und Port<input class="mono" data-k="hostport" data-port="' + esc(d.target.split(":")[1]) + '" value="' + esc(d.target) + '" spellcheck="false"><span class="ferr" aria-live="polite"></span></label>' +
      '<label class="fld">Unit<input class="num unit" value="' + esc(unitTxt(d)) + '" disabled title="aus der Registerliste"></label></div>' +
      '<div><label class="fld">Zwischenspeicher<span class="fu"><input class="num" data-k="cache_ttl" value="' + esc(nf(d.cache_ttl, 1)) + '" inputmode="decimal"><span>s</span></span><span class="meta">0 = aus</span></label>' +
      '<label class="fld">Mindestabstand<span class="fu"><input class="num" data-k="min_gap_ms" value="' + esc(d.min_gap_ms) + '" inputmode="numeric"><span>ms</span></span></label>' +
      '<label class="fld">Keepalive<span class="fu"><input class="num" data-k="keepalive_s" value="' + esc(d.keepalive_s == null ? "" : nf(d.keepalive_s, 0)) + '" inputmode="decimal" placeholder="aus"><span>s</span></span></label></div></div>' +
      '<div class="toggles"><label class="tline"><span class="tgl"><input type="checkbox" data-k="writable"' + (d.writable ? " checked" : "") + "><span></span></span>beschreibbar</label>" +
      (d.hauptschalter ? '<label class="tline"><span class="tgl"><input type="checkbox" data-k="hauptschalter"' + (d.hauptschalter.freigegeben ? " checked" : "") + "><span></span></span>Haupt/Standby freigegeben</label>" : "") + "</div>" +
      (d.writable ? '<details id="wr-' + d.id + '"><summary>Freigegebene Register · ' + (d.write_rules || []).length + ' freigegeben</summary><div class="dc">' + (rules ? '<ul class="rules">' + rules + "</ul>" : '<p class="muted">Keine Register freigegeben.</p>') + "</div></details>" : "") + "</section>";
  }).join("");
  const sys = S.systeme.map((s) => sysRow(s.name, (s.ips || []).join(", "))).join("");
  return crumbs([["Übersicht", "/"], ["Einstellungen", "/einstellungen"]]) + phead("Einstellungen", pl.lang) + '<div class="cards">' +
    card("Geräte", hint, add, ' id="geraete"') + devs + card("Smarthome-Systeme", '<div id="syslist">' + sys + '</div><div class="row"><button class="btn" id="addsys"' + (sfull ? ' aria-disabled="true" aria-describedby="slimit"' : "") + '>System hinzufügen</button></div>' + (sfull ? '<div id="slimit">' + proRow("Ohne Freischaltung sind bis zu " + smax + " Smarthome-Systeme möglich. Mit " + esc(P().pro_kuerzel) + " sind es mehr.") + "</div>" : ""), "", ' id="systeme"') + accessCard() + X.cards.map((f) => f()).join("") + "</div>" +
    '<div class="foot" id="foot" hidden><div class="in"><span>Ungespeicherte Änderungen</span><div class="right"><button class="btn" id="undo">Verwerfen</button><button class="btn pri" id="save">Speichern</button></div></div></div>';
}
function accessCard() {
  const A = ADM(), env = A.quelle === "umgebung", vor = S.admin_vorschlag;
  const tip = !env && vor && !A.netze.includes(vor) ? '<div class="row"><button class="btn" data-admin="vorschlag"><span>Mein Netz hinzufügen (<span class="mono">' + esc(vor) + "</span>)</span></button></div>" : "";
  return card("Zugriff", '<label class="fld">Wer bedienen darf<input class="mono" id="adm" value="' + esc(A.netze.join(", ")) + '" spellcheck="false"' + (env ? " disabled" : "") + "></label>" +
    '<p class="meta">' + (env ? envNetze(A) : "IP-Adressen oder Netze, mit Komma getrennt, z. B. 192.0.2.0/24. Alle anderen Rechner sehen die Steuerseite nur.") + "</p>" + tip +
    (NV().verfuegbar ? '<div class="toggles"><label class="tline"><span class="tgl"><input type="checkbox" id="nup"' + (NV().an ? " checked" : "") + '><span></span></span>Nach neuen Versionen suchen</label></div>' +
      '<p class="meta">Fragt beim Start und danach höchstens einmal am Tag nur die aktuelle Versionsnummer ab, ohne Kennung, und zeigt bei einer neuen Version einen Hinweis. Ein Update wird nicht heruntergeladen.</p>' : ""), "", ' id="zugriff"');
}
const sysRow = (name, ips) => '<div class="srow" data-sys><label class="fld">Name<input data-s="name" value="' + esc(name) + '" maxlength="40"></label><label class="fld">IP-Adressen, mit Komma getrennt<input class="mono" data-s="ips" value="' + esc(ips) + '" spellcheck="false"><span class="ferr" aria-live="polite"></span></label><button class="btn" data-del>Entfernen</button></div>';

// ---- Rendern ohne Fokus-, Scroll- und Aufklappverlust -------------------------------------
function morph(el, html) { const t = document.createElement("template"); t.innerHTML = html; patch(el, t.content); }
function patch(a, b) {
  const an = [...a.childNodes], bn = [...b.childNodes];
  for (let i = 0; i < bn.length; i++) {
    const x = an[i], y = bn[i];
    if (!x) { a.appendChild(y.cloneNode(true)); continue; }
    if (x.nodeType !== y.nodeType || x.nodeName !== y.nodeName || (x.nodeType === 1 && x.id !== y.id)) { a.replaceChild(y.cloneNode(true), x); continue; }
    if (x.nodeType === 3) { if (x.data !== y.data) x.data = y.data; continue; }
    if (x.nodeType !== 1) continue;
    if (x.hasAttribute("data-nomorph")) continue; // Eingaben und Ergebnisse des Nutzers
    const own = x === document.activeElement && /^(INPUT|SELECT|TEXTAREA)$/.test(x.nodeName);
    for (const at of [...x.attributes]) if (!y.hasAttribute(at.name) && !(x.nodeName === "DETAILS" && at.name === "open")) x.removeAttribute(at.name);
    for (const at of [...y.attributes]) if (x.getAttribute(at.name) !== at.value) x.setAttribute(at.name, at.value);
    if (x.nodeName === "INPUT" && !own && x.type !== "file") { if (x.type === "checkbox" || x.type === "radio") x.checked = y.hasAttribute("checked"); else x.value = y.getAttribute("value") || ""; }
    patch(x, y);
    if (x.nodeName === "SELECT" && !own) { const sel = y.querySelector("option[selected]"); if (sel) x.value = sel.value; }
  }
  for (let i = an.length - 1; i >= bn.length; i--) a.removeChild(an[i]);
}

function page() {
  for (const f of X.pages) { const r = f(); if (r != null) return r; }
  if (path === "/") return pHome();
  if (path === "/geraete") return pDevices();
  if (seg[0] === "geraete") {
    const d = devById(seg[1]);
    if (!d) return notFound("Gerät");
    if (seg.length === 2) return pDevice(d);
    if (seg[2] === "register" && seg.length === 3) return pRegisters(d);
    return notFound();
  }
  const f = seg.length === 1 && { systeme: pSystems, statistik: pStats, latenz: pLatency, automatik: pAuto, einstellungen: pSettings, info: pInfo }[seg[0]];
  return f ? f() : notFound();
}
function render() {
  if (!S || popBusy) return;
  head();
  const c = $("#content");
  if (path === "/einstellungen" && dirtyCards.size) return; // Formular gehört dem Nutzer, bis gespeichert oder verworfen
  morph(c, page());
  c.classList.toggle("stale", offline);
  X.rendered.forEach((f) => f());
  if (offline) $$("button,select,input", c).forEach((el) => { el.setAttribute("aria-disabled", "true"); el.title = OFFLINE_TIP; });
  else if (ro()) $$("button,select,textarea,input:not([type=search])", c).forEach((el) => { el.setAttribute("aria-disabled", "true"); el.title = RO_TIP; if (el.type === "checkbox" || el.tagName === "SELECT") el.disabled = true; else if (el.tagName === "INPUT" || el.tagName === "TEXTAREA") el.readOnly = true; });
  if (firstLoad) {
    firstLoad = false;
    const t = location.hash && document.getElementById(location.hash.slice(1));
    const h = t && t.id === "freischaltung" ? t.querySelector("h2") : !t && $("h1", c);
    if (h) h.focus({ preventScroll: !!t });
    if (t) { t.scrollIntoView(); if (t.classList.contains("dset")) { t.classList.add("mark"); setTimeout(() => t.classList.remove("mark"), 1500); } }
  }
}

async function load() {
  try {
    const r = await fetch("/api/status", { cache: "no-store" });
    if (!r.ok) throw new Error(r.status);
    S = await r.json(); X.loaded.forEach((f) => f()); offline = false; lastOk = new Date().toLocaleTimeString("de-AT");
    const now = Date.now() / 1000;
    for (const d of S.devices) { const v = ms(d); if (v != null) { const h = (hist[d.id] = hist[d.id] || []); h.push([now, v]); if (h.length > 400) h.shift(); } }
  } catch (e) { offline = true; }
  render();
}

// ---- Rückfrage-Popover (alt → neu) ---------------------------------------------------------
function confirmPop(anchor, o) {
  closePop(); popBusy = true;
  const veil = document.createElement("div"); veil.id = "veil"; document.body.appendChild(veil);
  const p = document.createElement("div"); p.id = "pop"; p.setAttribute("role", "dialog"); p.setAttribute("aria-modal", "true"); p.setAttribute("aria-labelledby", "pop-h");
  p.innerHTML = '<h3 id="pop-h">' + esc(o.title) + "</h3>" + (o.change ? '<p class="chg">' + esc(o.change) + "</p>" : "") + (o.text ? '<p class="small">' + esc(o.text) + "</p>" : "") +
    '<div class="acts"><button class="btn" data-x>Abbrechen</button><button class="btn ' + (o.danger ? "danger" : "pri") + '" data-y>' + esc(o.ok) + "</button></div>";
  document.body.appendChild(p);
  const r = anchor.getBoundingClientRect();
  p.style.left = Math.max(12, Math.min(r.left, innerWidth - p.offsetWidth - 12)) + "px";
  p.style.top = (r.bottom + 8 + p.offsetHeight > innerHeight ? Math.max(12, r.top - p.offsetHeight - 8) : r.bottom + 8) + "px";
  p.querySelector("[data-x]").focus();
  const cancel = () => { closePop(); render(); const back = o.back ? o.back() : anchor; back && back.focus(); };
  veil.onclick = cancel; p.querySelector("[data-x]").onclick = cancel;
  p.querySelector("[data-y]").onclick = () => { closePop(); o.go(); };
  p.addEventListener("keydown", (e) => {
    if (e.key === "Escape") { e.preventDefault(); cancel(); }
    if (e.key === "Tab") { const f = $$("button", p); const i = f.indexOf(document.activeElement); if (e.shiftKey ? i === 0 : i === f.length - 1) { f[e.shiftKey ? f.length - 1 : 0].focus(); e.preventDefault(); } }
  });
}
/** Geräte gibt es noch nicht in der Oberfläche: Fenster mit Pfad, Beispiel und Neustart-Hinweis (G240).
 *  In der Windows-App öffnet „Einstellungsdatei öffnen“ die Datei (main.rs fängt einstellungen.invalid ab). */
function geraetHinweis(anchor) {
  closePop(); popBusy = true;
  // Knopf nur im Fenster der Server-App selbst (sie setzt __MBP_APP__, der Client nicht) und mit Bedienrecht;
  // im Client, im Browser und im Docker nur Pfad und Beispiel
  const win = NST().art === "windows", app = win && !ro() && window.__MBP_APP__ === true;
  const pfad = win ? "%APPDATA%\\MBP\\mbp.json" : "/config/mbp.json";
  const bsp = '{\n  "name": "Wechselrichter",\n  "host": "192.0.2.10",\n  "port": 502,\n  "listen": 1501\n}';
  const veil = document.createElement("div"); veil.id = "veil"; document.body.appendChild(veil);
  const p = document.createElement("div"); p.id = "pop"; p.className = "mddlg geraete"; p.tabIndex = -1; p.setAttribute("role", "dialog"); p.setAttribute("aria-modal", "true"); p.setAttribute("aria-labelledby", "pop-h");
  p.innerHTML = '<h3 id="pop-h">Geräte eintragen und entfernen</h3><div class="mdtext"><p>Geräte trägst Du derzeit in der Einstellungsdatei ein, in der Liste <span class="mono">devices</span>:</p>' +
    '<p class="mono">' + esc(pfad) + "</p>" + (win && !app ? "<p>Die Datei liegt auf dem Rechner, auf dem " + esc(P().name) + " läuft.</p>" : "") + '<pre class="mono bsp">' + esc(bsp) + "</pre>" +
    '<p>Diesen Eintrag setzt Du zwischen die eckigen Klammern von <span class="mono">devices</span>, mehrere trennst Du mit einem Komma. <span class="mono">host</span> und <span class="mono">port</span> sind die Adresse des Geräts, über den Port <span class="mono">listen</span> erreichen es Deine Systeme.</p>' +
    "<p>Zum Entfernen löschst Du den Eintrag des Geräts aus dieser Liste. Die Steuerseite kann Geräte noch nicht anlegen oder entfernen.</p>" +
    "<p>Danach " + esc(P().name) + " neu starten: " + (win ? "über das Symbol in der Taskleiste beenden und wieder starten." : "den Container neu starten.") + "</p></div>" +
    '<div class="acts">' + (app ? '<button class="btn pri" data-o>Einstellungsdatei öffnen</button>' : "") + '<button class="btn' + (app ? "" : " pri") + '" data-x>Schließen</button></div>';
  document.body.appendChild(p);
  const x = p.querySelector("[data-x]"), o = p.querySelector("[data-o]"); (o || x).focus();
  const zu = () => { closePop(); anchor && anchor.focus(); };
  veil.onclick = zu; x.onclick = zu;
  if (o) o.onclick = () => { location.href = "http://einstellungen.invalid/"; };
  p.addEventListener("keydown", (e) => {
    if (e.key === "Escape") { e.preventDefault(); zu(); }
    if (e.key === "Tab") { const f = $$("button", p); const i = f.indexOf(document.activeElement); if (i < 0 || (e.shiftKey ? i === 0 : i === f.length - 1)) { f[e.shiftKey ? f.length - 1 : 0].focus(); e.preventDefault(); } }
  });
}
function closePop() { ["#pop", "#veil"].forEach((s) => { const el = $(s); el && el.remove(); }); popBusy = false; }

// ---- Bedienung -----------------------------------------------------------------------------
const content = $("#content");
const blocked = (el) => offline || ro() || el.getAttribute("aria-disabled") === "true" || (el.closest("[aria-disabled='true']") !== null);
const curDev = () => seg[0] === "geraete" && S && devById(seg[1]);
content.addEventListener("click", (e) => {
  if (X.click.some((f) => f(e))) return;
  const lab = e.target.closest("label.rad");
  if (lab && blocked(lab)) { e.preventDefault(); return; }
  const b = e.target.closest("button"); if (!b) return;
  if (blocked(b)) { e.preventDefault(); if (b.id === "addbtn" && !offline && $("#limit")) $("#limit").scrollIntoView({ block: "nearest" }); return; }
  if (X.button.some((f) => f(b))) return;
  if (b.dataset.admin === "nehmen") { act("/api/einstellungen", { admin_nets: [...ADM().netze, S.admin_vorschlag] }, "Gespeichert."); return; }
  if (b.dataset.admin === "lokal") { localStorage.setItem("mbp.admin.nur_lokal", "1"); render(); return; }
  if (b.dataset.admin === "vorschlag") { const i = $("#adm"); i.value = (i.value.trim().replace(/,\s*$/, "") ? i.value.trim().replace(/,\s*$/, "") + ", " : "") + S.admin_vorschlag; markDirty("#zugriff"); b.closest(".row").remove(); i.focus(); return; }
  const d = curDev();
  if (b.dataset.act === "neuverbinden") act("/api/neuverbinden", { geraet: d.name }, "Verbindung wird neu aufgebaut.");
  if (b.dataset.act === "cache") act("/api/cache", { geraet: d.name }, "Zwischenspeicher geleert.");
  if (b.dataset.act === "lesen") {
    api("/api/lesen", { geraet: d.name, unit: $("#rl-u").value, adresse: $("#rl-a").value, anzahl: $("#rl-n").value, fc: $("#rl-f").value })
      .then((j) => { $("#rl-out").textContent = j.fehler || (j.werte || []).map((w) => w.adresse + ": " + w.u16 + " (" + w.s16 + ")").join("  ·  "); })
      .catch((err) => { $("#rl-out").textContent = err.message; });
  }
  if (b.dataset.main != null) {
    const on = b.dataset.main === "1", m = d.hauptschalter, offTxt = m.aus_label || "Standby", cur = m.stand == null ? "unbekannt" : m.stand ? "Haupt" : offTxt;
    if (m.stand === on) return;
    confirmPop(b, { title: d.title + (on ? " in Hauptbetrieb setzen?" : " auf " + offTxt + " setzen?"), change: cur + " → " + (on ? "Haupt" : offTxt),
      text: "Das Gerät wird per Modbus geschaltet.", ok: on ? "Haupt" : offTxt, danger: !on, go: () => act("/api/hauptschalter", { geraet: d.name, ein: on }) });
  }
  if (b.dataset.mode) {
    const sys = b.dataset.sys, cur = (d.modes || {})[sys] || "normal", nw = b.dataset.mode, lab2 = (k) => MODES.find((x) => x[0] === k)[1];
    if (cur === nw) return;
    const why = { normal: "Anfragen von " + sys + " gehen wieder an das Gerät.", getrennt: "Verbindungen von " + sys + " zu diesem Gerät werden getrennt und abgewiesen.", demo: sys + " bekommt plausible Demowerte statt der echten Werte. Schreibzugriffe bleiben im Proxy." }[nw];
    confirmPop(b, { title: "Modus für " + sys + " ändern?", change: lab2(cur) + " → " + lab2(nw), text: why, ok: lab2(nw), danger: nw !== "normal", back: () => b.parentElement.querySelector('[aria-checked="true"]'), go: () => act("/api/modus", { geraet: d.name, system: sys, modus: nw }) });
  }
  if (b.dataset.nl) chargeClick(b, d);
  if (b.dataset.sw) act("/schalter", b.dataset.sw === "pause" ? pauseBis() : { stellung: b.dataset.sw });
  if (b.dataset.pm) { pauseMin = +b.dataset.pm; if (S.schalter.wirksam === "pause") act("/schalter", pauseBis()); else render(); }
  if (b.dataset.sf) { statFilter = b.dataset.sf; render(); }
  if (b.dataset.so) { // aufklappen; der Fokus bleibt auf dem Taster desselben Geräts
    const n = b.dataset.so; statOpen.has(n) ? statOpen.delete(n) : statOpen.add(n); render();
    const f = $$("[data-so]").find((x) => x.dataset.so === n); if (f && document.activeElement !== f) f.focus();
  }
  if (b.id === "hidehint") { localStorage.setItem("mbp.prohint.streifen", "aus"); render(); $("h1").focus(); }
  if (b.id === "addbtn") geraetHinweis(b);
  if (b.id === "addsys") { $("#syslist").insertAdjacentHTML("beforeend", sysRow("", "")); markDirty("#systeme"); $("#syslist [data-sys]:last-child input").focus(); }
  if (b.dataset.del != null) {
    const row = b.closest("[data-sys]"), name = row.querySelector('[data-s="name"]').value || "Dieses System";
    confirmPop(b, { title: name + " entfernen?", text: "Wirksam erst nach „Speichern“.", ok: "Entfernen", danger: true, go: () => { row.remove(); markDirty("#systeme"); } });
  }
  if (b.id === "undo") { dirtyCards.clear(); $$(".cdot").forEach((x) => x.remove()); content.innerHTML = ""; render(); }
  if (b.id === "save") saveSettings();
});
function chargeClick(b, d) {
  const n = NL(), a = b.dataset.nl, names = joinAnd(n.speicher.map((s) => s.replace(/^SAX-/, ""))), raw = -Math.round(kwSel * 10000 / 13.8); // wie raw_for() im Core
  if (a === "start") confirmPop(b, { title: "Netzladung starten?", change: "Speicher " + names + " laden mit " + kwTxt(kwSel) + " aus dem Netz",
    text: "Endet bei 100 % an allen Speichern, nach 6 h, bei Entladung oder mit „Netzladung beenden“. Der Proxy schreibt an " + n.master + ": 40051 = 1, 40050 = 120, 40049 = " + nf(raw) + ".",
    ok: "Laden starten", danger: true, go: () => act("/api/netzladung", { aktion: "start", kw: kwSel }, "Netzladung gestartet.") });
  if (a === "voll") confirmPop(b, { title: "Vollladung starten?", change: "Speicher " + names + " auf 100 % laden mit " + kwTxt(kwSel),
    text: "Setzt den oberen Kalibrierpunkt. Dauert je nach Ladestand einige Stunden, höchstens 6 h. Den unteren Punkt setzt nur die automatische Kalibrierung des Speichers.",
    ok: "Vollladung starten", danger: true, go: () => act("/api/netzladung", { aktion: "voll", kw: kwSel }, "Vollladung gestartet.") });
  if (a === "stop") { const k = n.kontrolle || {};
    const txt = k.art === "system" ? "Die Ladung wurde über " + k.system + " gestartet. Trotzdem hier beenden?" : k.art === "automatik" ? "Die Ladung wurde von der Automatik gestartet. Trotzdem hier beenden?" : "Die Speicher kehren zur Smartmeter-Regelung zurück.";
    confirmPop(b, { title: "Netzladung beenden?", text: txt + " Der Proxy schreibt 40049 = 0, 40051 = 0, 40050 = 300.", ok: "Beenden", danger: true, go: () => act("/api/netzladung", { aktion: "stop" }, "Netzladung beendet.") }); }
}
content.addEventListener("change", (e) => {
  const t = e.target, d = curDev();
  if (X.change.some((f) => f(t))) return;
  if (blocked(t)) { e.preventDefault(); render(); return; }
  if (t.dataset.act === "aktiv") {
    const on = t.checked;
    confirmPop(t, { title: "Geräteverbindung " + (on ? "aktivieren?" : "deaktivieren?"), change: on ? "aus → ein" : "ein → aus",
      text: on ? "Der Proxy verbindet sich wieder mit dem Gerät." : "Der Proxy trennt die Verbindung zum Gerät. Clients bekommen Fehler oder ihre Ersatzwerte.",
      ok: on ? "Aktivieren" : "Deaktivieren", danger: !on, go: () => act("/api/aktiv", { geraet: d.name, aktiv: on }) });
  }
  if (t.dataset.wr != null) {
    const nw = t.value, old = d.priority, oldTxt = old === "keiner" ? "keinem System" : old;
    confirmPop(t, { title: "Schreibrecht von " + oldTxt + " auf " + nw + " übertragen?", change: oldTxt + " → " + nw, text: "Danach darf nur " + nw + " auf " + d.title + " schreiben.", ok: "Übertragen",
      back: () => $$("[data-wr]").find((r) => r.value === old) || $("[data-wr]"), go: () => act("/api/prioritaet", { geraet: d.name, prioritaet: nw }) });
  }
  if (t.dataset.fb) {
    const nw = t.value, old = t.dataset.old, sys = t.dataset.fb, [art, v] = nw.split(":");
    confirmPop(t, { title: "Verhalten bei Ausfall für " + sys + " ändern?", change: fbText(old) + " → " + fbText(nw), text: "Gilt, wenn " + d.title + " nicht antwortet.", ok: "Ändern",
      go: () => act("/api/ausfall", { geraet: d.name, system: sys, art, max_alter: art === "letzter" ? +v : undefined, versuche: art === "wiederholen" ? +v : undefined }) });
  }
});
content.addEventListener("keydown", (e) => { if (popBusy && e.target.dataset && e.target.dataset.wr != null && e.key.startsWith("Arrow")) e.preventDefault(); });
content.addEventListener("input", (e) => {
  const t = e.target;
  if (t.id === "rq") { regQuery = t.value; render(); return; }
  if (t.id === "nlkw") { kwSel = +t.value; localStorage.setItem("mbp.nl.kw", kwSel); $("#nlv").textContent = kwTxt(kwSel); $("#nlj").textContent = "= " + kwTxt(kwSel / NL().speicher.length) + " je Speicher"; t.setAttribute("aria-valuetext", kwTxt(kwSel)); return; }
  if (X.input.some((f) => f(t))) return;
  if (path !== "/einstellungen") return;
  const box = t.closest("[data-dev]"); markDirty(box ? box.dataset.dev : t.closest("#zugriff") ? "#zugriff" : "#systeme");
  if (t.dataset.k === "hostport") fieldErr(t, checkHostPort(t.value, t.dataset.port));
  if (t.dataset.s === "ips") fieldErr(t, t.value.split(",").map((x) => x.trim()).filter(Boolean).every(isIp) ? "" : "Bitte IPv4-Adressen, z. B. 192.0.2.10");
});
const isIp = (s) => /^(25[0-5]|2[0-4]\d|1?\d?\d)(\.(25[0-5]|2[0-4]\d|1?\d?\d)){3}$/.test(s);
function checkHostPort(v, port) {
  const [h, p] = v.trim().split(":");
  if (!isIp(h)) return "Bitte eine IPv4-Adresse, z. B. 192.0.2.10:502";
  if (p !== undefined && p !== port) return "Den Port ändert man derzeit in der Konfigurationsdatei.";
  return "";
}
function fieldErr(input, msg) { input.classList.toggle("bad", !!msg); input.setAttribute("aria-invalid", !!msg); const e = input.parentElement.querySelector(".ferr"); if (e) e.textContent = msg; }
function markDirty(key) {
  dirtyCards.add(key); const f = $("#foot"); if (f) f.hidden = false;
  const box = key[0] === "#" ? $(key) : $$(".dset").find((x) => x.dataset.dev === key);
  if (box && !box.querySelector(".cdot")) box.querySelector("h2").insertAdjacentHTML("beforeend", '<i class="cdot" role="img" aria-label="geändert"></i>');
}
async function saveSettings() {
  const bad = $(".bad", content);
  if (bad) { toast("Bitte zuerst die markierten Felder korrigieren.", true); bad.focus(); return; }
  const geraete = {};
  $$(".dset").forEach((box) => {
    if (!dirtyCards.has(box.dataset.dev)) return;
    const g = {};
    $$("[data-k]", box).forEach((i) => {
      const k = i.dataset.k;
      if (k === "hostport") g.host = i.value.trim().split(":")[0];
      else if (k === "title") g.title = i.value.trim();
      else if (i.type === "checkbox") g[k] = i.checked;
      else g[k] = i.value.trim() === "" ? null : Number(i.value.replace(",", "."));
    });
    geraete[box.dataset.dev] = g;
  });
  const body = { geraete };
  if (dirtyCards.has("#systeme")) body.systeme = $$("[data-sys]").map((box) => ({ name: box.querySelector('[data-s="name"]').value.trim(), ips: box.querySelector('[data-s="ips"]').value.split(",").map((x) => x.trim()).filter(Boolean) })).filter((s) => s.name);
  if (dirtyCards.has("#zugriff")) {
    const a = $("#adm"), norm = (v) => v.split(",").map((x) => x.trim()).filter(Boolean).join(",");
    if (a && !a.disabled && norm(a.value) !== ADM().netze.join(",")) body.admin_nets = a.value;
    const u = $("#nup"); if (u && u.checked !== NV().an) body.updatepruefung = u.checked;
  }
  try { await api("/api/einstellungen", body); dirtyCards.clear(); $$(".cdot").forEach((x) => x.remove()); toast("Gespeichert."); content.innerHTML = ""; await load(); } catch (err) { toast(err.message, true); }
}
window.addEventListener("beforeunload", (e) => { if (dirtyCards.size || X.dirty.some((f) => f())) { e.preventDefault(); e.returnValue = ""; } });
themeApply();
load();
setInterval(() => { if (!popBusy && !document.hidden) load(); }, 3000);

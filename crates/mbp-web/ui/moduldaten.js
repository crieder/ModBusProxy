// MBP: Karte „Moduldaten“ in den Einstellungen (alle Ausgaben). Läuft im selben Abschluss wie app.js, nach app.js eingefügt;
// das Formular „Baum bearbeiten“ der Pro-Ausgabe nutzt dieselben Hilfsfunktionen.
// Demo-Ansicht: ?demo=md_aktiv|md_laedt|md_fehler|md_zurueck|md_gesperrt|md_leer|md_suche (nur Anzeige, auf /einstellungen und im Baum-Formular)
const MD_DEMO = /^md_(aktiv|laedt|fehler|zurueck|gesperrt|leer|suche)$/.test(new URLSearchParams(location.search).get("demo") || "") ? new URLSearchParams(location.search).get("demo") : null;
const MD_DEMO_LISTE = [["Acme Solar", "AS-410M", 410], ["Acme Solar", "AS-400M", 400], ["Acme Solar", "AS-425M Bifacial Glas-Glas", 425], ["Beta Energy", "BE-375", 375], ["Gamma PV", "G-450 HC", 450]];
function mdDemo() {
  if (!MD_DEMO || !S || !S.moduldaten) return;
  const a = { stand: "16.12.2026", geladen: "23.12.2026 14:30", anzahl: 21418, herkunft: "direkt" }, v = { stand: "09.12.2026", geladen: "16.12.2026 03:10", anzahl: 21377, herkunft: "direkt" };
  const base = { quelle: S.moduldaten.quelle, eigene: 3, auto: true, naechste: "30.12.2026", hinweis: false, bytes: 0, total: 0 };
  S.moduldaten = Object.assign(base, {
    md_aktiv: { zustand: "aktiv", aktiv: a, vorher: v },
    md_laedt: { zustand: "laedt", aktiv: a, schritt: "Lade Liste …", bytes: 4404019, total: 10485760 },
    md_fehler: { zustand: "fehler", aktiv: a, vorher: v, hinweis: true, fehler: "Die neue Liste hat 20 % weniger Module als die bisherige. Das wirkt unvollständig." },
    md_zurueck: { zustand: "zurueckgefallen", aktiv: v, hinweis: true, grund: "Die Datei hat nicht das erwartete Format." },
    md_gesperrt: { zustand: "aktiv", aktiv: a, vorher: v, auto: false, gesperrt: true },
    md_leer: { zustand: "leer", aktiv: null, auto: false, eigene: 0 },
    md_suche: { zustand: "aktiv", aktiv: a, vorher: v },
  }[MD_DEMO]);
}
const mdDemoBand = () => MD_DEMO ? '<div class="band demo">Demo-Ansicht „' + esc(MD_DEMO) + '“: nur Anzeige. <a href="' + path + '">Zur Live-Ansicht</a></div>' : "";
const th = (n) => String(Math.round(n || 0)).replace(/\B(?=(\d{3})+(?!\d))/g, "\u202f");
const MD_NOTE = (q) => "Die Liste der " + q + " lädst Du selbst herunter. Für ihre Nutzung gelten die Bedingungen der " + q + ".";
const MD_COU = "https://www.energy.ca.gov/conditions-of-use", MD_LISTE = "https://solarequipment.energy.ca.gov/Home/PVModuleList";
// Hinweistexte zur Quelle der Modulliste
const MD_GESPERRT = "Die CEC lässt den automatischen Abruf derzeit nicht zu. Lade die Liste auf energy.ca.gov herunter und importiere sie hier.";
function mdSrc(m) {
  return "<p>Quelle: PV Module List der California Energy Commission (CEC). ModBusProxy liefert diese Liste nicht mit. Du lädst sie selbst direkt bei der CEC herunter, auf Knopfdruck oder, wenn Du es einschaltest, regelmäßig automatisch.</p>" +
    '<p>Dabei erhält die CEC Deine IP-Adresse. Für die Nutzung der Liste gelten die Bedingungen der CEC: <a href="' + MD_COU + '" target="_blank" rel="noopener">energy.ca.gov/conditions-of-use</a>.</p>' +
    "<p>Die CEC hat ModBusProxy weder geprüft noch empfiehlt sie es. Alle Angaben ohne Gewähr.</p>" +
    '<p class="stand">' + (m.aktiv ? "Stand der Liste: " + esc(m.aktiv.stand) + "." : "Noch keine Liste geladen.") + "</p>";
}
// Eigene Module gibt es nur in Pro (Baum-Formular im Energiefluss); die freie Ausgabe erwähnt sie nicht
const mdEig = () => X.frei && (pro() || (S.moduldaten && S.moduldaten.eigene > 0));
const mdKeep = (m) => m.aktiv ? "Der vorige Stand bleibt." : mdEig() ? "Es bleibt bei eigenen Modulen." : "Versuch es später noch einmal oder importiere die Datei.";
let mdPrev = null, mdMsg = "", mdSeen = false, mdListe = null;
function mdDl(m, own) {
  return '<dl class="frei"><dt>Abgerufen am</dt><dd>' + esc(m.geladen) + '</dd><dt>Module</dt><dd class="num">' + th(m.anzahl) +
    (mdEig() ? '</dd><dt>Eigene Module</dt><dd class="num">' + th(own) : "") + "</dd><dt>Herkunft</dt><dd>" + (m.herkunft === "datei" ? "aus Datei" : "direkt geladen") + "</dd></dl>";
}
function mdSuche(m) {
  if (!m.aktiv && !(mdEig() && m.eigene > 0)) return "";
  return '<div class="fld mdsuche" id="md-such" data-nomorph><label for="md-q">Modul suchen</label><input type="search" id="md-q" autocomplete="off" spellcheck="false"' + (MD_DEMO === "md_suche" ? ' value="e s"' : "") + ">" +
    '<span class="meta" id="md-qs" role="status">Hersteller oder Typ, mindestens 2 Zeichen</span><div id="md-res"></div></div>';
}
function mdCard() {
  const m = S && S.moduldaten; if (!m) return "";
  const z = m.zustand, busy = z === "laedt";
  if (mdPrev === "laedt" && z === "aktiv" && m.aktiv) mdMsg = "Moduldaten geladen: " + th(m.aktiv.anzahl) + " Module, Stand " + m.aktiv.stand + ".";
  if (z !== "aktiv") mdMsg = "";
  mdPrev = z;
  const liste = m.aktiv ? m.aktiv.geladen + "|" + m.aktiv.anzahl : "";
  if (mdListe !== null && liste !== mdListe) setTimeout(mdNeu, 0); // nach Laden oder Löschen neu suchen
  mdListe = liste;
  if (m.hinweis && !mdSeen && path === "/einstellungen") { mdSeen = true; api("/api/moduldaten", { aktion: "gesehen" }).catch(() => {}); }
  const pl = { aktiv: pill("ok", "aktiv"), fehler: pill("err", "Fehler"), zurueckgefallen: pill("warn", "voriger Stand"), laedt: '<span class="pill p-neutral nodot"><span class="spin sm" aria-hidden="true"></span>lädt …</span>', leer: "" }[z] || "";
  let top = "", say = "", count = "";
  if (z === "leer") top = "<p>" + (mdEig() ? "Noch keine Moduldaten geladen. Ohne Liste trägst Du Module von Hand ein." : "Lade zuerst die Modulliste, dann kannst Du hier nach Modulen suchen.") + "</p>";
  if (busy) {
    const known = m.total > 0, pct = known ? Math.min(100, Math.round(100 * m.bytes / m.total)) : 0, mb = (b) => nf(b / 1048576, 1);
    top = '<div class="mdbar' + (known ? "" : " indet") + '" role="progressbar" aria-label="Moduldaten laden"' + (known ? ' aria-valuemin="0" aria-valuemax="100" aria-valuenow="' + pct + '"' : "") + '><i style="width:' + (known ? pct : 30) + '%"></i></div>';
    say = esc(m.schritt || "Lade Liste …");
    if ((m.schritt || "").startsWith("Lade")) count = mb(m.bytes) + (known ? " von " + mb(m.total) : "") + " MB";
  }
  if (z === "fehler") say = '<span class="err-t">' + esc(m.fehler) + " " + mdKeep(m) + "</span>";
  if (z === "zurueckgefallen" && m.aktiv) say = '<span class="warn-t">Die neue Liste ließ sich nicht verwenden. MBP nutzt wieder den Stand vom ' + esc(m.aktiv.stand) + ".</span>" + (m.grund ? ' <span class="muted">' + esc(m.grund) + "</span>" : "");
  if (z === "aktiv" && mdMsg) say = esc(mdMsg);
  const line = '<p class="mdline' + (say || count ? "" : " vh") + '"><span role="status">' + say + "</span>" + (count ? ' <span class="muted num">' + count + "</span>" : "") + "</p>";
  const dl = m.aktiv && !busy ? mdDl(m.aktiv, m.eigene) : "";
  const dis = busy ? ' aria-disabled="true"' : "";
  const c = !!m.gesperrt;
  const btns = (c ? '<div class="hint" role="status">' + svg("info") + "<span>" + esc(MD_GESPERRT).replace("energy.ca.gov", '<a href="' + MD_LISTE + '" target="_blank" rel="noopener">energy.ca.gov</a>') + "</span></div>" : "") +
    '<div class="row mdbtns"><button type="button" class="btn' + (c ? "" : " pri") + '" data-md="laden"' + dis + '>Modulliste jetzt von der CEC laden</button><button type="button" class="btn' + (c ? " pri" : "") + '" data-md="datei"' + dis + ">Datei importieren…</button>" +
    (m.vorher && !busy ? '<button type="button" class="btn" data-md="vorher">Vorigen Stand verwenden</button>' : "") +
    (m.aktiv && !busy ? '<button type="button" class="btn dangero mddel" data-md="loeschen">Liste löschen</button>' : "") + "</div>";
  const auto = '<div class="mdauto"><label class="tline"><span class="tgl"><input type="checkbox" data-md-auto' + (m.auto ? " checked" : "") + dis + '><span></span></span>Modulliste automatisch aktualisieren</label>' +
    '<p class="meta">Prüft höchstens einmal in der Woche bei der CEC, ob es eine neue Liste gibt, und lädt sie nur dann. Ab Werk aus.</p>' +
    (m.auto && m.naechste ? '<p class="meta">Nächste Prüfung: ' + esc(m.naechste) + ".</p>" : "") + "</div>";
  const own = mdEig() ? '<p class="meta">Eigene Module bleiben bei jedem Laden erhalten.</p>' : "";
  return card("Moduldaten", mdDemoBand() + top + line + dl + (busy ? "" : mdSuche(m)) + '<div class="mdsrc">' + mdSrc(m) + "</div>" + btns + own + auto, pl, ' id="moduldaten"').replace("<h2>", '<h2 tabindex="-1">');
}
// ---- Suche: ab 2 Zeichen, 200 ms Pause, veraltete Antworten verwerfen --------------------------
const md = { t: 0, q: "" };
const mdU = (v, u, d) => v == null ? null : nf(v, d) + NNBSP + u;
function mdCell(cls, label, v) { return v == null ? '<td class="r leer"' + (label ? ' data-l="' + label + '"' : "") + '><span role="img" aria-label="keine Angabe">–</span></td>' : '<td class="' + cls + '"' + (label ? ' data-l="' + label + '"' : "") + ">" + esc(v) + "</td>"; }
function mdZeigen(rows, n, fehler) {
  const st = $("#md-qs"), res = $("#md-res"), q = ($("#md-q") || {}).value || ""; if (!st || !res) return;
  if (fehler) { st.textContent = "Die Suche hat nicht geklappt. Versuch es noch einmal."; res.innerHTML = ""; return; }
  if (q.trim().length < 2) { st.textContent = "Hersteller oder Typ, mindestens 2 Zeichen"; res.innerHTML = ""; return; }
  st.textContent = !n ? "Kein Modul gefunden. Versuch es nur mit dem Hersteller oder einem Teil des Typs." : n > rows.length ? th(n) + " Treffer, die ersten " + rows.length + " sind zu sehen. Tippe mehr ein, um genauer zu suchen." : n === 1 ? "1 Treffer" : th(n) + " Treffer";
  res.innerHTML = !rows.length ? "" : '<div class="mdres" tabindex="0" role="region" aria-label="Gefundene Module"><table><thead><tr><th>Hersteller</th><th>Typ</th><th class="r">Leistung</th><th class="r">Uoc</th><th class="r">Isc</th><th class="r">Zellen</th></tr></thead><tbody>' +
    rows.map((r) => "<tr>" + '<td class="h">' + esc(r.hersteller) + "</td>" + '<td class="t">' + esc(r.typ) + (r.eigen ? ' <span class="pill p-neutral">eigen</span>' : "") + "</td>" +
      mdCell("r", "", mdU(r.wp, "Wp", 0)) + mdCell("r", "Uoc", mdU(r.voc, "V", 1)) + mdCell("r", "Isc", mdU(r.isc, "A", 1)) + mdCell("r", "Zellen", r.zellen == null ? null : String(r.zellen)) + "</tr>").join("") + "</tbody></table></div>";
}
async function mdRun(q) {
  md.t = 0;
  if (MD_DEMO) {
    const w = q.toLowerCase().split(/\s+/).filter(Boolean);
    const liste = [{ hersteller: "Acme Solar", typ: "AS-410M", wp: 410, voc: 37.3, isc: 13.9, zellen: 108 }, { hersteller: "Acme Solar", typ: "AS-425M Bifacial Glas-Glas Doppelglas Halbzellen Full Black 2384 × 1134 mm", wp: 425, voc: 38.9, isc: 13.8, zellen: 132 },
      { hersteller: "Beta Energy Systems International Corporation", typ: "BE-375", wp: 375 }, { hersteller: "Gamma PV", typ: "G-450 HC", wp: 450, voc: 41.2, isc: 13.9, zellen: 144 }];
    if (mdEig()) liste.unshift({ hersteller: "Acme Solar", typ: "AS-999", wp: 450, eigen: true });
    const rows = liste.filter((m) => w.every((x) => (m.hersteller + " " + m.typ).toLowerCase().includes(x))); mdZeigen(rows, rows.length); return;
  }
  try { const j = await (await fetch("/api/moduldaten/suche?q=" + encodeURIComponent(q))).json(); if (q !== md.q) return; mdZeigen(j.module || [], j.treffer || 0); }
  catch (_) { if (q === md.q) mdZeigen([], 0, true); }
}
function mdSuchen(q) {
  clearTimeout(md.t); md.q = q;
  if (q.trim().length < 2) { mdZeigen([], 0); return; }
  md.t = setTimeout(() => mdRun(q), 200);
}
function mdNeu() { const i = $("#md-q"); if (i && i.value.trim().length >= 2) mdSuchen(i.value); }
// ---- Dialoge -----------------------------------------------------------------------------------
function mdVeil() { const v = document.createElement("div"); v.id = "veil"; v.className = "dim"; document.body.appendChild(v); return v; }
function mdPlace(p) {
  if (innerWidth < 768) { Object.assign(p.style, { left: "12px", right: "12px", top: "auto", bottom: "12px" }); return; }
  p.style.left = Math.max(12, (innerWidth - p.offsetWidth) / 2) + "px"; p.style.top = Math.max(12, (innerHeight - p.offsetHeight) / 3) + "px";
}
function mdTrap(p, e) { const f = $$("button, input, [tabindex='0']", p); const i = f.indexOf(document.activeElement); if (e.shiftKey ? i <= 0 : i === f.length - 1) { f[e.shiftKey ? f.length - 1 : 0].focus(); e.preventDefault(); } }
function mdAutoDialog() {
  closePop(); popBusy = true;
  const veil = mdVeil(), back = () => { const s = $("[data-md-auto]"); s && s.focus(); };
  const p = document.createElement("div"); p.id = "pop"; p.className = "mddlg"; p.setAttribute("role", "dialog"); p.setAttribute("aria-modal", "true"); p.setAttribute("aria-labelledby", "pop-h");
  p.innerHTML = '<h3 id="pop-h">Modulliste automatisch aktualisieren?</h3><div class="mdtext" tabindex="0">' + mdSrc(S.moduldaten) + '</div><div class="acts"><button class="btn" data-x>Abbrechen</button><button class="btn pri" data-y>Einschalten</button></div>';
  document.body.appendChild(p); mdPlace(p);
  p.querySelector("[data-x]").focus();
  const cancel = () => { closePop(); render(); back(); };
  veil.onclick = cancel; p.querySelector("[data-x]").onclick = cancel;
  p.querySelector("[data-y]").onclick = async () => { closePop(); if (MD_DEMO) { render(); toast("Demo-Ansicht: nichts ausgeführt."); } else await act("/api/moduldaten", { aktion: "auto", an: true }, "Automatische Aktualisierung an."); back(); };
  p.addEventListener("keydown", (e) => { if (e.key === "Escape") { e.preventDefault(); cancel(); } if (e.key === "Tab") mdTrap(p, e); });
}
function mdDialog(anchor) {
  closePop(); popBusy = true;
  const veil = mdVeil();
  const p = document.createElement("div"); p.id = "pop"; p.className = "mddlg"; p.setAttribute("role", "dialog"); p.setAttribute("aria-modal", "true"); p.setAttribute("aria-labelledby", "pop-h");
  p.innerHTML = '<h3 id="pop-h">Datei importieren</h3><p class="small">' + esc(MD_NOTE(S.moduldaten.quelle)) + '</p><div class="dropz"><label for="md-file"><b>Datei hierher ziehen</b>, <span>oder auswählen: CSV oder Excel</span></label>' +
    '<span class="frpick"><input type="file" id="md-file" accept=".csv,.xlsx,.xls"><span class="frname muted" id="md-name">Keine Datei gewählt</span></span></div><p class="mdline" role="status" id="md-st"></p><div class="acts"><button class="btn" data-x>Abbrechen</button></div>';
  document.body.appendChild(p); mdPlace(p);
  const inp = p.querySelector("#md-file"), st = p.querySelector("#md-st"), zone = p.querySelector(".dropz");
  inp.focus();
  let busy = false;
  const close = () => { closePop(); render(); anchor.focus(); };
  const send = async (f) => {
    if (!f || busy) return;
    busy = true; st.className = "mdline"; st.textContent = "Prüfe Liste …";
    try {
      const r = await fetch("/api/moduldaten/datei", { method: "POST", headers: { "Content-Type": "application/octet-stream" }, body: f });
      const j = await r.json().catch(() => ({}));
      if (!r.ok) throw new Error(j.error || "Fehler " + r.status);
      closePop(); toast("Moduldaten geladen: " + th(j.aktiv.anzahl) + " Module."); await load(); const h = $("#moduldaten h2"); h && h.focus();
    } catch (e) { busy = false; st.className = "mdline err-t"; st.textContent = e.message + (S.moduldaten.aktiv ? " Der vorige Stand bleibt." : mdEig() ? " Es bleibt bei eigenen Modulen." : ""); inp.value = ""; }
  };
  inp.onchange = () => { const f = inp.files[0]; const n = p.querySelector("#md-name"); n.textContent = f ? f.name : "Keine Datei gewählt"; n.classList.toggle("muted", !f); if (MD_DEMO) { st.textContent = "Demo-Ansicht: nichts importiert."; return; } send(f); };
  zone.ondragover = (e) => { e.preventDefault(); zone.classList.add("over"); };
  zone.ondragleave = () => zone.classList.remove("over");
  zone.ondrop = (e) => { e.preventDefault(); zone.classList.remove("over"); send(e.dataTransfer.files[0]); };
  veil.onclick = () => { if (!busy) close(); }; p.querySelector("[data-x]").onclick = () => { if (!busy) close(); };
  p.addEventListener("keydown", (e) => { if (e.key === "Escape" && !busy) { e.preventDefault(); close(); } if (e.key === "Tab") mdTrap(p, e); });
}
async function mdAct(b) {
  const a = b.dataset.md, m = S.moduldaten, demo = () => (render(), toast("Demo-Ansicht: nichts ausgeführt."));
  const eig = mdEig() ? " Eigene Module bleiben." : "";
  if (MD_DEMO && a === "laden") { toast("Demo-Ansicht: nichts ausgeführt."); return; }
  if (a === "laden") { try { await api("/api/moduldaten", { aktion: "laden" }); } catch (e) { toast(e.message, true); } await load(); }
  else if (a === "datei") mdDialog(b);
  else if (a === "vorher") confirmPop(b, { title: "Zum Stand vom " + m.vorher.stand + " zurückkehren?", text: "Die aktuelle Liste wird verworfen." + eig, ok: "Zurückkehren",
    go: () => MD_DEMO ? demo() : act("/api/moduldaten", { aktion: "vorher" }, "Voriger Stand aktiv.") });
  else if (a === "loeschen") confirmPop(b, { title: "Modulliste löschen?", text: "Die geladene Liste und der vorige Stand werden gelöscht. Die automatische Aktualisierung wird ausgeschaltet." + eig, ok: "Löschen", danger: true,
    go: () => MD_DEMO ? demo() : act("/api/moduldaten", { aktion: "loeschen" }, "Modulliste gelöscht.") });
}
X.warn.push((u) => u === "/einstellungen" && S && S.moduldaten && S.moduldaten.hinweis);
X.cards.push(mdCard);
X.loaded.push(mdDemo);
X.loaded.push(() => { if (MD_DEMO === "md_suche") setTimeout(mdNeu, 0); });
X.button.push((b) => { if (b.dataset.md) { mdAct(b); return true; } return false; });
// über X.change, damit der Schalter keine „ungespeicherte Änderung“ der Einstellungen auslöst
X.change.push((t) => {
  if (!t.hasAttribute || !t.hasAttribute("data-md-auto")) return false;
  if (blocked(t)) { render(); return true; }
  if (!t.checked) { if (MD_DEMO) render(); else act("/api/moduldaten", { aktion: "auto", an: false }); return true; }
  if (S.moduldaten.bestaetigt && !MD_DEMO) { act("/api/moduldaten", { aktion: "auto", an: true }, "Automatische Aktualisierung an."); return true; }
  t.checked = false;
  mdAutoDialog();
  return true;
});
X.input.push((t) => { if (t.hasAttribute && t.hasAttribute("data-md-auto")) return true; if (t.id !== "md-q") return false; mdSuchen(t.value); return true; }); // Suche und Schalter sind keine ungespeicherten Änderungen
X.change.push((t) => t.id === "md-q");
content.addEventListener("keydown", (e) => { if (e.target.id === "md-q" && e.key === "Escape" && e.target.value) { e.preventDefault(); e.target.value = ""; mdSuchen(""); } });

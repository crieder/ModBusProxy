// SPDX-License-Identifier: GPL-3.0-only
// Startbildschirm: Adresse prüfen (Rust-Befehl `pruefen`), merken, dann die Steuerseite des MBP im selben Webview
// öffnen. Texte aus texte.js, Erkennung der Server-Variante aus erkennung.js.
'use strict';

const SPEICHER = 'mbpc.zuletzt';
const AUTOSTART = 'mbpc.autostart';
const MAX_GEMERKT = 5;
const T = window.MBPC_TEXTE;
const invoke = window.__TAURI__ ? window.__TAURI__.core.invoke : null;
const $ = (id) => document.getElementById(id);
/** Sprache der App (bis 2.0.x nur Deutsch); bestimmt auch die Fassung der Datenschutzerklärung */
const SPRACHE = document.documentElement.lang || 'de';
const zeitFormat = new Intl.RelativeTimeFormat(SPRACHE, { numeric: 'auto' });
let produkt = {};
let produktName = '';

/** Text mit Platzhaltern {name}, {adresse}, … */
function text(schluessel, werte = {}) {
  return T[schluessel].replace(/\{(\w+)\}/g, (_, k) => (k === 'name' ? produktName : werte[k] ?? ''));
}

function texteSetzen() {
  document.title = produktName;
  document.querySelectorAll('[data-text]').forEach((el) => { el.textContent = text(el.dataset.text); });
  $('adresse').placeholder = text('platzhalter');
  $('knopftext').textContent = text('verbinden');
}

/** Einträge: { adresse, zeit (ms), variante, version, pro } */
function gemerkt() {
  try {
    const a = JSON.parse(localStorage.getItem(SPEICHER) || '[]');
    return Array.isArray(a) ? a.filter((e) => e && typeof e.adresse === 'string') : [];
  } catch { return []; }
}

function speichern(liste) {
  localStorage.setItem(SPEICHER, JSON.stringify(liste.slice(0, MAX_GEMERKT)));
}

function merken(adresse, erkannt) {
  const eintrag = { adresse, zeit: Date.now(), variante: erkannt.variante, version: erkannt.version, pro: erkannt.pro };
  speichern([eintrag, ...gemerkt().filter((e) => e.adresse !== adresse)]);
}

function vergessen(adresse) {
  speichern(gemerkt().filter((e) => e.adresse !== adresse));
  zeigeListe();
}

function vorZeit(ms) {
  const s = Math.round((ms - Date.now()) / 1000);
  const stufen = [[60, 'second'], [3600, 'minute', 60], [86400, 'hour', 3600], [Infinity, 'day', 86400]];
  for (const [grenze, einheit, teiler = 1] of stufen) {
    if (Math.abs(s) < grenze) return zeitFormat.format(Math.round(s / teiler), einheit);
  }
  return '';
}

function varianteText(e) {
  if (!e.variante) return '';
  const teil = e.version ? text('version', { version: e.version }) : text('variante', { variante: e.variante });
  return e.pro ? `${teil} · ${text('pro')}` : teil;
}

function zeigeListe() {
  const liste = gemerkt();
  $('liste').replaceChildren(...liste.map((e) => {
    const li = document.createElement('li');

    const los = document.createElement('button');
    los.type = 'button';
    los.className = 'eintrag';
    const ziel = document.createElement('span');
    ziel.className = 'ziel';
    ziel.textContent = e.adresse;
    const info = document.createElement('span');
    info.className = 'info';
    info.textContent = [vorZeit(e.zeit), varianteText(e)].filter(Boolean).join(' · ');
    los.append(ziel, info);
    los.addEventListener('click', () => verbinden(e.adresse));

    const mehr = document.createElement('button');
    mehr.type = 'button';
    mehr.className = 'mehr';
    mehr.textContent = '\u22ee';
    mehr.setAttribute('aria-label', text('mehr', { adresse: e.adresse }));
    mehr.setAttribute('aria-expanded', 'false');

    const weg = document.createElement('button');
    weg.type = 'button';
    weg.className = 'entfernen';
    weg.textContent = text('entfernen');
    weg.hidden = true;
    weg.addEventListener('click', () => vergessen(e.adresse));

    mehr.addEventListener('click', () => {
      weg.hidden = !weg.hidden;
      mehr.setAttribute('aria-expanded', String(!weg.hidden));
      if (!weg.hidden) weg.focus();
    });
    li.append(los, weg, mehr);
    return li;
  }));
  $('zuletzt').hidden = liste.length === 0;
}

function fehlerZeigen(code, adresse) {
  const m = $('meldung');
  $('meldungstext').textContent = text(`fehler_${code}`, { adresse });
  m.hidden = false;
  $('adresse').classList.add('fehler');
}

function sperren(an) {
  $('verbinden').disabled = an;
  $('adresse').readOnly = an;
  $('knopftext').textContent = text(an ? 'verbinde' : 'verbinden');
}

async function verbinden(eingabe) {
  const feld = $('adresse');
  feld.value = eingabe.trim();
  $('meldung').hidden = true;
  feld.classList.remove('fehler');
  if (!feld.value) { fehlerZeigen('format', ''); return; }
  if (navigator.onLine === false) { fehlerZeigen('kein_netz', feld.value); return; }
  sperren(true);
  try {
    const { adresse, status } = await invoke('pruefen', { adresse: feld.value });
    feld.value = adresse;
    merken(adresse, window.MbpcErkennung.erkennen(status));
    location.href = `http://${adresse}/`;
  } catch (f) {
    if (f && f.adresse) feld.value = f.adresse;
    fehlerZeigen(f && T[`fehler_${f.code}`] ? f.code : 'keine_antwort', feld.value);
    sperren(false);
  }
}

/** Ansichten über den Hash, damit die Zurück-Geste sie schließt: '' Start, #info, #lizenz, #dritte, #datenschutz.
 *  Je Ansicht: Seitentitel (Schlüssel in texte.js) und die Ansicht, zu der der Pfeil führt. */
const ANSICHTEN = {
  info: { titel: 'info', eltern: '' },
  lizenz: { titel: 'lizenztext', eltern: 'info' },
  dritte: { titel: 'drittlizenzen', eltern: 'info' },
  datenschutz: { titel: 'datenschutz', eltern: 'info' },
};

const ansichtVon = (hash) => (Object.hasOwn(ANSICHTEN, hash.slice(1)) ? hash.slice(1) : '');

async function zeigeAnsicht(ereignis) {
  const ziel = ansichtVon(location.hash);
  const a = ANSICHTEN[ziel];
  const ansicht = !a ? 'start' : ziel === 'info' ? 'info' : 'text';
  for (const id of ['start', 'info', 'text']) $(id).hidden = id !== ansicht;
  $('leiste').hidden = !a;
  // Kam man über einen Link aus der übergeordneten Ansicht, führt der Pfeil per history.back() zurück,
  // damit Pfeil und Zurück-Geste denselben Verlauf nehmen
  if (a && ereignis && history.state === null) {
    const vorher = new URL(ereignis.oldURL).hash.slice(1);
    history.replaceState({ eltern: vorher === a.eltern }, '');
  }
  if (a) $('seitentitel').textContent = text(a.titel);
  const inhalt = $('volltext');
  inhalt.replaceChildren();
  inhalt.classList.toggle('dse', ziel === 'datenschutz');
  if (ziel === 'datenschutz') {
    let dse = T[`dse_${SPRACHE}`] || T.dse_de;
    // Absatz zur Update-Prüfung nur dort, wo sie es gibt (Windows), vor den Rechten
    if (update.verfuegbar) { const u = T[`dse_update_${SPRACHE}`] || T.dse_update_de, i = dse.lastIndexOf('\n\n**'); dse = i < 0 ? dse + '\n\n' + u : dse.slice(0, i) + '\n\n' + u + dse.slice(i); }
    inhalt.replaceChildren(...auszeichnen(dse));
  } else if (ansicht === 'text') {
    try { inhalt.replaceChildren(...fliesstext(await invoke('lizenztext', { welcher: ziel }))); } catch { /* außerhalb der App */ }
  }
  window.scrollTo(0, 0);
  if (a && ereignis) $('seitentitel').focus();
}

function pfeilZurueck() {
  const a = ANSICHTEN[ansichtVon(location.hash)];
  if (!a) return;
  if (history.state && history.state.eltern) history.back();
  else location.replace(`#${a.eltern}`);
}

/** Lizenztexte als Fließtext: Leerzeilen trennen Absätze, ein einfacher Zeilenumbruch wird zum Leerzeichen. Er
 *  bleibt vor Aufzählungen, Angaben wie „Lizenz: …“ und Copyright-Zeilen sowie nach einem Doppelpunkt. Der erste
 *  Absatz und eingerückte Absätze (zentrierte Überschriften der Vorlage) werden zentriert und fett, Zeilen nur aus
 *  „=“ oder „-“ entfallen und machen den Absatz davor zur Überschrift. */
const NEUE_ZEILE = /^(?:[-*•]\s|[a-z]\)\s|\(\d{1,2}\)\s|\p{Lu}[\p{L}-]{1,20}(?: \p{L}+){0,2}: |Copyright\b|\([cC]\)|©)/u;

function fliesstext(quelle) {
  const bloecke = [];
  let zeilen = [];
  const ende = (ueberschrift) => {
    if (zeilen.length) bloecke.push({ zeilen, ueberschrift });
    zeilen = [];
  };
  for (const z of quelle.replace(/\r/g, '').split('\n')) {
    if (!z.trim()) ende(false);
    else if (/^\s*([=-])\1{9,}\s*$/.test(z)) ende(true);
    else zeilen.push(z.trimEnd());
  }
  ende(false);
  return bloecke.map(({ zeilen: zs, ueberschrift }, i) => {
    // Überschrift: höchstens drei eingerückte Zeilen, keine Aufzählung. Die erste Zeile einer Lizenzdatei kommt
    // ohne Einrückung an (lizenzen.py kürzt den Text).
    const titel = i === 0 || (zs.length <= 3 && !/^(?:[-*•]|\(?[a-z0-9]{1,2}[.)])\s/.test(zs[0].trim())
      && zs.every((z, k) => (k === 0 && zs.length > 1) || /^ {8,}\S/.test(z)));
    const p = document.createElement(titel ? 'h2' : 'p');
    if (titel) p.className = 'titel';
    else if (ueberschrift) p.className = 'abschnitt';
    zs.forEach((z, j) => {
      const t = z.trim();
      if (j > 0) {
        const weich = !titel && !NEUE_ZEILE.test(t) && !zs[j - 1].endsWith(':');
        p.append(weich ? ' ' : document.createElement('br'));
      }
      p.append(...umbrechbar(t));
    });
    return p;
  });
}

/** URLs umbrechen nur nach einem „/“, nie am Bindestrich: Teilstücke ohne Umbruch, dazwischen <wbr> */
function umbrechbar(zeile) {
  const teile = [];
  let rest = 0;
  for (const m of zeile.matchAll(/https?:\/\/\S+/g)) {
    teile.push(zeile.slice(rest, m.index));
    const url = document.createElement('span');
    url.className = 'url';
    m[0].split(/(?<=\/)(?!\/)/).forEach((stueck, i) => {
      if (i) url.append(document.createElement('wbr'));
      const s = document.createElement('span');
      s.textContent = stueck;
      url.append(s);
    });
    teile.push(url);
    rest = m.index + m[0].length;
  }
  teile.push(zeile.slice(rest));
  return teile.filter((t) => t !== '');
}

/** Kleine Auszeichnung der Texte aus texte.js: Absätze, Listen mit „- “, **fett**, *kursiv* (ohne innerHTML) */
function auszeichnen(quelle) {
  const inline = (zeile) => {
    const teile = [];
    const re = /\*\*(.+?)\*\*|\*(.+?)\*/g;
    let rest = 0;
    for (const m of zeile.matchAll(re)) {
      teile.push(document.createTextNode(zeile.slice(rest, m.index)));
      const el = document.createElement(m[1] ? 'strong' : 'em');
      el.textContent = m[1] || m[2];
      teile.push(el);
      rest = m.index + m[0].length;
    }
    teile.push(document.createTextNode(zeile.slice(rest)));
    return teile;
  };
  return quelle.split('\n\n').map((block) => {
    const zeilen = block.split('\n');
    const frag = document.createDocumentFragment();
    const p = document.createElement('p');
    p.append(...inline(zeilen.filter((z) => !z.startsWith('- ')).join(' ')));
    if (p.textContent) frag.append(p);
    const punkte = zeilen.filter((z) => z.startsWith('- '));
    if (punkte.length) {
      const ul = document.createElement('ul');
      for (const z of punkte) {
        const li = document.createElement('li');
        li.append(...inline(z.slice(2)));
        ul.append(li);
      }
      frag.append(ul);
    }
    return frag;
  });
}

async function statistikSchalter() {
  const box = $('statistik');
  try { box.checked = await invoke('statistik_status'); } catch { box.disabled = true; return; }
  box.addEventListener('change', () => { invoke('statistik_setzen', { an: box.checked }).catch(() => {}); });
}

let update = { verfuegbar: false };
// „1.0.0-beta.1“ → „1.0.0 Beta 1“, wie in der Kopfzeile des MBP
const versionText = (v) => { const [n, z = ''] = String(v || '').split(/-(.*)/); return z ? n + ' ' + z.charAt(0).toUpperCase() + z.slice(1).replace(/\./g, ' ') : n; };

async function updateSchalter() {
  try { update = (await invoke('update_status')) || update; } catch { return; }
  const zeile = $('update-zeile'), box = $('updatepruefung'), neu = $('start-neu');
  zeile.hidden = !update.verfuegbar;
  box.checked = !!update.an;
  // Die Adresse steht fest im Programm (Rust), aus dem Netz kommt nur die geprüfte Nummer
  neu.hidden = !(update.verfuegbar && update.an && update.version);
  if (!neu.hidden) {
    const v = versionText(update.version);
    neu.textContent = text('neu', { version: v }); neu.href = update.url; neu.setAttribute('aria-label', text('neu_aria', { version: v }));
  }
}

function infoSetzen() {
  const v = produkt.version ? text('app_version', { version: versionText(produkt.version) }) : '';
  $('info-version').textContent = v; $('start-version').textContent = v; $('leiste-version').textContent = v;
  const quelle = $('quellcode');
  quelle.href = text('quell_url', { tag: produkt.quell_tag || '' });
  quelle.rel = 'noopener';
}

document.addEventListener('DOMContentLoaded', async () => {
  try { produkt = (await invoke('produkt')) || {}; } catch { /* außerhalb der App */ }
  produktName = produkt.name || '';
  texteSetzen();
  infoSetzen();
  statistikSchalter();
  await updateSchalter();
  $('updatepruefung').addEventListener('change', async (e) => { await invoke('update_setzen', { an: e.target.checked }).catch(() => {}); updateSchalter(); });
  window.addEventListener('hashchange', zeigeAnsicht);
  $('pfeil').setAttribute('aria-label', text('zurueck'));
  $('pfeil').addEventListener('click', pfeilZurueck);
  zeigeAnsicht();
  $('formular').addEventListener('submit', (e) => { e.preventDefault(); verbinden($('adresse').value); });
  const liste = gemerkt();
  zeigeListe();
  if (liste.length) $('adresse').value = liste[0].adresse;
  // Nur beim App-Start direkt verbinden, nicht wenn man über Zurück hierher kommt
  if (liste.length && !location.hash && !sessionStorage.getItem(AUTOSTART)) {
    sessionStorage.setItem(AUTOSTART, '1');
    verbinden(liste[0].adresse);
  } else {
    sessionStorage.setItem(AUTOSTART, '1');
  }
});

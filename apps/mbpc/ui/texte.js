// SPDX-License-Identifier: GPL-3.0-only
// Alle Texte des Startbildschirms, jeder genau einmal. {name} kommt aus produkt.json.
window.MBPC_TEXTE = {
  titel: '{name}',
  untertitel: 'Mit ModBusProxy verbinden',
  adresse: 'Adresse',
  platzhalter: '192.0.2.20:1500',
  verbinden: 'Verbinden',
  verbinde: 'Verbinde…',
  zuletzt: 'Zuletzt verbunden',
  mehr: 'Mehr zu {adresse}',
  entfernen: 'Entfernen',
  variante: 'ModBusProxy {variante}',
  version: 'ModBusProxy {version}',
  pro: 'Pro',
  info: 'Info',
  app_version: 'Version {version}',
  info_untertitel: 'Fernbedienung für ModBusProxy',
  copyright: '© Software.Solutions.ForYou.at',
  gpl: 'Freie Software unter der GPL-3.0. Ohne Gewährleistung.',
  lizenztext: 'Lizenztext',
  quellcode: 'Quellcode',
  quell_url: 'https://github.com/crieder/ModBusProxy/tree/{tag}',
  drittlizenzen: 'Drittlizenzen',
  hinweise: 'Hinweise',
  datenschutz: 'Datenschutz',
  update_schalter: 'Nach neuen Versionen suchen',
  update_hinweis: 'Fragt beim Start und danach höchstens einmal am Tag nur die aktuelle Versionsnummer ab, ohne Kennung, und zeigt bei einer neuen Version einen Hinweis. Ein Update wird nicht heruntergeladen.',
  neu: 'Neue Client-Version {version} verfügbar',
  neu_aria: 'Neue Client-Version {version} verfügbar, öffnet die Produktseite im Browser',
  // Absatz zur Update-Prüfung, nur unter Windows, vor „Deine Rechte“ eingefügt
  dse_update_de: `**Update-Prüfung.** Beim Start und danach höchstens einmal am Tag lädt ModBusProxy Client vom Server des Entwicklers software.solutions.foryou.at eine kleine Datei mit der aktuellen Versionsnummer. Dabei sieht der Server Deine IP-Adresse, den Zeitpunkt und die Programmkennung ModBusProxy Client/<Version>. Bei dieser Prüfung wird keine Kennung der Installation, des Geräts oder des Nutzers gesendet. Das Zugriffsprotokoll wird nach ca. 31 Tagen gelöscht. Ist eine neuere Version verfügbar, zeigt ModBusProxy Client neben der Versionsanzeige einen Hinweis mit Link zur Produktseite. ModBusProxy Client lädt und installiert dabei nichts.
- *Rechtsgrundlage:* Unser berechtigtes Interesse, Dich auf sichere und aktuelle Versionen hinzuweisen (Art. 6 Abs. 1 lit. f DSGVO).
- *Abschalten:* Unter „Info“ „Nach neuen Versionen suchen“ ausschalten. ModBusProxy Client fragt dann nicht mehr nach und lässt sich weiter verwenden.`,
  dse_update_en: `**Update check.** At startup and then at most once a day, ModBusProxy Client downloads a small file with the current version number from the developer's server software.solutions.foryou.at. The server sees your IP address, the time, and the program identifier ModBusProxy Client/<version>. No ID for the installation, the device, or the user is sent with this check. The access log is deleted after approx. 31 days. If a newer version is available, ModBusProxy Client shows a notice with a link to the product page next to the version number. ModBusProxy Client does not download or install anything.
- *Legal basis:* Our legitimate interest in pointing you to secure, up-to-date versions (Art. 6(1)(f) GDPR).
- *Turning it off:* Turn off "Check for new versions" under "Info". ModBusProxy Client then stops checking and can still be used.`,
  // Datenschutzerklärung, Auszeichnung: **fett**, *kursiv*, Zeilen mit „- “ als Liste.
  // Angezeigt wird die Fassung in der Sprache der App (<html lang>), nicht der Systemsprache.
  dse_de: `**Lokal gespeichert.** Die Adresse Deines ModBusProxy und die Einstellungen speichert ModBusProxy Client nur auf diesem Gerät. ModBusProxy Client verbindet sich nur mit Deinem eigenen ModBusProxy. Der Entwickler erhält diese Daten nicht.

**Deine Rechte.** Du hast das Recht auf Auskunft, Berichtigung, Löschung, Einschränkung und Widerspruch sowie das Recht auf Beschwerde bei der Datenschutzbehörde. Kontakt: siehe Impressum auf software.solutions.foryou.at.`,
  dse_en: `**Stored locally.** ModBusProxy Client stores the address of your ModBusProxy and the settings only on this device. ModBusProxy Client connects only to your own ModBusProxy. The developer does not receive this data.

**Your rights.** You have the right of access, rectification, erasure, restriction, and objection, and the right to lodge a complaint with the data protection authority. Contact: see the legal notice at software.solutions.foryou.at.`,
  zurueck: 'Zurück',
  fehler_praefix: 'Fehler:',
  fehler_format: 'Das ist keine gültige Adresse. Beispiel: 192.0.2.20:1500',
  fehler_port: 'Ungültiger Port. Erlaubt ist 1–65535.',
  fehler_keine_antwort: 'Keine Antwort von {adresse}. Sind dieses Gerät und ModBusProxy im selben Netz?',
  fehler_kein_mbp: 'Unter dieser Adresse läuft kein ModBusProxy.',
  fehler_kein_netz: 'Keine Netzverbindung. Verbinde Dich mit dem Netz, in dem ModBusProxy läuft.',
};

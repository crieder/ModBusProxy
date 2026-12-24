// SPDX-License-Identifier: GPL-3.0-only
// Alle Texte des Startbildschirms, jeder genau einmal. {name} kommt aus produkt.json.
window.MBPC_TEXTE = {
  titel: '{name}',
  untertitel: 'Mit MBP verbinden',
  adresse: 'Adresse',
  platzhalter: '192.0.2.20:1500',
  verbinden: 'Verbinden',
  verbinde: 'Verbinde…',
  zuletzt: 'Zuletzt verbunden',
  mehr: 'Mehr zu {adresse}',
  entfernen: 'Entfernen',
  variante: 'MBP {variante}',
  version: 'MBP {version}',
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
  datenschutz: 'Datenschutz',
  statistik_schalter: 'Nutzungsstatistik senden',
  statistik_hinweis: 'Was gesendet wird, steht unter Datenschutz.',
  // Datenschutzerklärung, Auszeichnung: **fett**, *kursiv*, Zeilen mit „- “ als Liste.
  // Angezeigt wird die Fassung in der Sprache der App (<html lang>), nicht der Systemsprache.
  dse_de: `**Lokal gespeichert.** Die Adresse Deines MBP und die Einstellungen speichert ModBusProxy Client nur auf diesem Gerät. ModBusProxy Client verbindet sich nur mit Deinem eigenen MBP. Der Entwickler erhält diese Daten nicht.

**Nutzungsstatistik.** Beim Start und danach höchstens alle drei Stunden, solange ModBusProxy Client läuft, sendet ModBusProxy Client an software.solutions.foryou.at eine zufällige Kennung dieser Installation, die Programmversion, das Datum und die gerundete Laufzeit. Die Kennung erzeugt ModBusProxy Client nur dafür. Sie ist nicht aus Gerät, Konto oder Benutzername abgeleitet. Namen, Konten, Dateien, Messwerte oder andere Inhalte werden nicht gesendet. Die Nutzungsstatistik gehört zum Programm.
- *Wozu:* Mit möglichst wenigen Daten die Zahl der Installationen und die durchschnittliche Laufzeit kennen und Weiterentwicklung, Wartung und Server danach ausrichten.
- *Wer:* Verantwortlich ist Software.Solutions.ForYou.at, Inhaber Carsten Rieder (siehe Impressum). Server und Hoster sind in Österreich, die Daten bleiben in der EU.
- *Wie lange:* Einträge zu einer Kennung bis zu Deinem Widerspruch, spätestens 12 Monate nach der letzten Übermittlung. Das Zugriffsprotokoll des Servers ca. 31 Tage, Sicherungskopien des Hosters 48 Stunden. Zusammengefasste Zahlen ohne Kennung bewahren wir auf.
- *Rechtsgrundlage:* Unser berechtigtes Interesse (Art. 6 Abs. 1 lit. f DSGVO). Die Daten sind pseudonym, enthalten keine Inhalte, und wir verknüpfen sie mit nichts anderem. Das Statistik-Skript speichert Deine IP-Adresse nicht, sie steht nur im Zugriffsprotokoll des Servers.
- *Dein Recht:* Du kannst jederzeit widersprechen (Art. 21 DSGVO), indem Du unter „Info“ „Nutzungsstatistik senden“ ausschaltest. ModBusProxy Client sendet dann nichts mehr, bittet den Server, die Daten dieser Installation zu löschen, und löscht die Kennung. Ohne Internetverbindung holt ModBusProxy Client die Löschbitte beim nächsten Start nach. ModBusProxy Client lässt sich danach weiter verwenden.

**Deine Rechte.** Du hast das Recht auf Auskunft, Berichtigung, Löschung, Einschränkung und Widerspruch sowie das Recht auf Beschwerde bei der Datenschutzbehörde. Kontakt: siehe Impressum auf software.solutions.foryou.at.`,
  dse_en: `**Stored locally.** ModBusProxy Client stores the address of your MBP and the settings only on this device. ModBusProxy Client connects only to your own MBP. The developer does not receive this data.

**Usage statistics.** At startup and then at most every three hours while it is running, ModBusProxy Client sends a random ID for this installation, the program version, the date, and the rounded run time to software.solutions.foryou.at. ModBusProxy Client creates the ID only for this purpose. It is not derived from the device, an account, or the user name. No names, accounts, files, readings, or other content are sent. The usage statistics are part of the program.
- *Why:* To know, with as little data as possible, the number of installations and the average run time, and to plan development, maintenance, and servers accordingly.
- *Who:* The controller is Software.Solutions.ForYou.at, owner Carsten Rieder (see legal notice). Server and host are in Austria, and the data stays in the EU.
- *How long:* Entries for an ID are kept until you object, at the latest 12 months after the last transmission. The server access log is kept approx. 31 days, host backups 48 hours. We keep aggregated figures without an ID.
- *Legal basis:* Our legitimate interest (Art. 6(1)(f) GDPR). The data is pseudonymous, contains no content, and we do not link it to anything else. The statistics script does not store your IP address. It only appears in the server's access log.
- *Your right:* You can object at any time (Art. 21 GDPR) by turning off "Send usage statistics" under "Info". ModBusProxy Client then stops sending, asks the server to delete the data for this installation, and deletes the ID. Without an internet connection, ModBusProxy Client sends the deletion request at the next start. ModBusProxy Client can still be used afterward.

**Your rights.** You have the right of access, rectification, erasure, restriction, and objection, and the right to lodge a complaint with the data protection authority. Contact: see the legal notice at software.solutions.foryou.at.`,
  zurueck: 'Zurück',
  fehler_praefix: 'Fehler:',
  fehler_format: 'Das ist keine gültige Adresse. Beispiel: 192.0.2.20:1500',
  fehler_port: 'Ungültiger Port. Erlaubt ist 1–65535.',
  fehler_keine_antwort: 'Keine Antwort von {adresse}. Sind Handy und MBP im selben Netz?',
  fehler_kein_mbp: 'Unter dieser Adresse läuft kein ModBusProxy.',
  fehler_kein_netz: 'Keine Netzverbindung. Verbinde Dich mit dem Netz, in dem der MBP läuft.',
};

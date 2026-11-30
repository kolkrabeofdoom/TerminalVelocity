# TerminalVelocity 1.2.1 „Toeerst fraogen“

Folgerelease zum zweiten Sicherheitsreview. Der wichtigste Punkt: Mehrzeiliges Einfügen in PowerShell und CMD fragt jetzt vorher nach.

## Behoben in 1.2.1

- **Einfügen in PowerShell und CMD.** Beide Shells schalten keinen Bracketed-Paste-Modus ein. Eingefügter Text ging deshalb unverändert an die Shell, und jede Zeile lief sofort los. Bei untergeschobenem Inhalt aus einer Webseite (Pastejacking) ist das gefährlich. Jetzt zeigt TerminalVelocity mehrzeiligen Text vorher an und sendet ihn erst nach Bestätigung. Ein einzelner Zeilenumbruch am Ende wird abgeschnitten: Ein kopierter Befehl steht dann in der Eingabezeile und wartet auf Enter. Steuerzeichen wie Escape-Sequenzen werden in allen Shells entfernt. Git Bash verhält sich wie bisher.
- **KI-Übergabe.** Die Markierung der Terminalauswahl trägt pro Übergabe eine zufällige Kennung. Steht in der markierten Ausgabe selbst eine Endzeile, kann sie die Auswahl nicht mehr vorzeitig beenden.
- **CMD.** `cmd.exe` kommt zuerst aus `%SystemRoot%\System32` und nicht aus dem ersten passenden Ordner im PATH.
- **Plattdütsk.** Zwölf Texte waren in der plattdeutschen Oberfläche noch hochdeutsch: Bildmeldungen, Dateifilter, die Acryl-Meldung und der WinRM-Anmeldedialog.

## Neu in 1.2.0

- Eingabemethoden (IME) für Chinesisch, Japanisch und Koreanisch im Terminal.
- Screenreader-Unterstützung über die Windows-Bedienungshilfen.

## Hinweise zum Update

- `workspace.json` und `profiles.json` aus 1.0.x, 1.1.x und 1.2.0 können unverändert übernommen werden.

## Enthaltene Funktionen

- Tabs und verschachtelte Teilungen mit verschiebbaren Trennlinien, Übernahme lokaler Arbeitsordner und Neustart einzelner Sitzungen.
- PowerShell 7, CMD und optional Git Bash sowie Startmöglichkeiten für separat installierte Codex-, Claude-, Antigravity- und OpenAI-CLIs.
- Textauswahl, Zwischenablage mit Rückfrage bei mehrzeiligem Einfügen, erkannte Textlinks und wörtliche Suche im Terminalverlauf mit Treffernavigation.
- Bearbeitbare Übergabe markierter Terminalausgabe an eine neue KI-Sitzung, einschließlich vier erklärender Schnellaktionen. Gesendet wird erst nach Bestätigung im Entwurf.
- SSH über OpenSSH und PowerShell-Remoting über WinRM mit gespeicherten Verbindungen und Favoriten.
- Workspace-Wiederherstellung und benannte Projektprofile für Tabs, Programme, Verbindungen und Ordner. Dabei werden neue Prozesse gestartet.
- Lokaler UTF-8-Editor für ein Dokument bis 256 KiB: Syntaxfarben, Vor-/Rückwärtssuche, Undo/Redo, Einrückung, Konfliktprüfung beim Speichern und Schutz ungespeicherter Änderungen.
- PNG-, JPEG-, WebP- und BMP-Anzeige per Dateiauswahl, Drag-and-drop oder Kontextmenü auf einem erkannten lokalen Bildpfad; Sixel-Ausgabe aus Terminalprogrammen.
- Oberfläche wahlweise auf Hochdeutsch oder Plattdütsk (Ostwestfaolen), umschaltbar ohne Neustart.
- Ersatzschriften aus Windows für Symbole, Emoji sowie chinesische, japanische und koreanische Schrift.
- Eingabemethoden (IME) im Terminal und Unterstützung für Screenreader.
- Einstellbare Schriftgröße und Transparenz, optionale Hintergrundbilder mit Abdunklung, Aurora-/Phosphor-/Deep-Space-Effekte, Cursor-Schweif und Text-Nachleuchten.

## Download und Start

`TerminalVelocity-1.2.1-Windows-x64.zip` vollständig in einen beschreibbaren Ordner entpacken und `TerminalVelocity.exe` starten. Bitte auch `conpty.dll`, `OpenConsole.exe` und den Ordner `shells` mitnehmen.

Enthalten sind PowerShell 7.6.7, Microsoft ConPTY 1.25.260930003, das Git-Bash-Startskript, eine Sixel-Demo, Dokumentation und Lizenzdateien. Git Bash, OpenSSH und KI-CLIs sind nicht enthalten und werden bei Bedarf separat benötigt. Persönliche Einstellungen, SSH-Schlüssel und Zugangsdaten sind nicht Bestandteil des Pakets.

Die beigefügte `.sha256`-Datei enthält die ZIP-Prüfsumme. `BUILD-INFO.json` im Paket nennt den Quellcommit, die Toolchain, Laufzeitversionen und die Prüfsummen der enthaltenen Dateien.

## Bekannte Grenzen

- SSH- und WinRM-Verbindungen wurden mit echten Servern praktisch geprüft; die automatisierten Verbindungstests arbeiten weiterhin ohne Remote-Server.
- Native Dateidialoge, Explorer-Ablage, direktes Bildöffnen per Rechtsklick und Grafiktreiberverhalten sind noch nicht vollständig im sichtbaren Fenster geprüft.
- Eingabemethoden und Screenreader sind angebunden, aber noch nicht mit Microsoft-IME, NVDA oder JAWS im Alltag erprobt. Neue Terminalausgaben werden nicht automatisch vorgelesen.
- Emoji erscheinen schwarz-weiß; farbige Emoji kann der Renderer nicht darstellen.
- Fenster-, Layout- und Schriftgrößenänderungen löschen Terminalbilder. Sixel ist keine vollständige VT340-Emulation; Kitty-Grafikprotokoll, Bildzoom und Bildexport fehlen.
- Angezeigte Dateipfade werden aus Terminaltext erkannt. Mehrdeutige oder abgeschnittene Namen können eine manuelle Dateiauswahl erfordern. Remote-Pfade werden nicht als lokale Dateien geöffnet.
- Die plattdeutsche Übersetzung folgt ravensbergisch-lippischer Schreibung; Platt ist nicht genormt, Korrekturen sind willkommen. Release Notes und README gibt es nur auf Hochdeutsch.
- Workspace und Projektprofile speichern keine laufenden Prozesse, Ausgaben oder KI-Chats. Der Editor bietet keine Wiederherstellung nach einem erzwungenen Prozessabbruch.

## Prüfung

Der Release-Stand hat den Windows-CI-Ablauf auf GitHub Actions (Windows Server 2022, Rust 1.89.0) bestanden: Formatierung, `clippy` mit und ohne Feature `test-tools` ohne Warnungen, Abgleich des Vendor-Codes mit den crates.io-Originalen, 141 automatisierte Tests, Release-Build, vier PTY-Prüfungen mit echten PowerShell-, CMD- und Git-Bash-Sitzungen und die Prüfung, dass die ausgelieferte EXE keine Testmodi enthält. Das Einfügen mit Rückfrage wurde zusätzlich von Hand in PowerShell geprüft. Einzelheiten stehen im mitgelieferten `VERIFICATION.md`.

Die vollständige Bedienung ist in der README des Release-Tags dokumentiert: https://github.com/kolkrabeofdoom/TerminalVelocity/blob/v1.2.1/README.md

# TerminalVelocity 1.3.0 „Nigge Knöppe“

Programme wie Claude Code und Codex erkennen jetzt Umschalt+Enter. Dazu kommen drei Tastenkürzel, die bisher nie im Terminal ankamen, und eine Absturzursache weniger.

## Neu in 1.3.0

- **Kitty-Tastaturprotokoll.** Terminals meldeten Tasten bisher mehrdeutig: Umschalt+Enter sah aus wie Enter, Esc wie Strg+[. Programme, die das Kitty-Protokoll anfordern, bekommen Tasten jetzt eindeutig gemeldet, auf Wunsch auch das Loslassen. Zu diesen Programmen gehören Claude Code, Codex, Neovim und fish. Praktisch heißt das zum Beispiel: Umschalt+Enter erzeugt in KI-CLIs eine neue Zeile, statt abzuschicken. Die Anfrage läuft unter Windows durch ConPTY bis zum Terminal; Programme, die nicht danach fragen, merken nichts. Unter Einstellungen lässt sich das Protokoll abschalten, falls ein abgestürztes Programm den Modus eingeschaltet zurücklässt.

## Behoben in 1.3.0

- **Strg+X und Umschalt+Entf** kamen nie im Terminal an, weil die Oberflächenbibliothek daraus nur ein Ausschneiden-Ereignis macht. nano ließ sich zum Beispiel nicht mit Strg+X beenden.
- **Umschalt+Einfg** fügt jetzt ein, statt ^V zu senden.
- **Absturz durch Steuersequenzen.** Ein Programm konnte das Terminal mit 4096 Kitty-Modusanfragen zum Absturz bringen. Der Fehler liegt in alacritty_terminal und ist dort auch in 0.26.0 noch vorhanden.

## Behoben in 1.2.1

- Mehrzeiliges Einfügen in PowerShell und CMD fragt vorher nach; Steuerzeichen werden beim Einfügen immer entfernt.
- Zufällige Kennung an der Terminalauswahl bei der KI-Übergabe; `cmd.exe` aus `System32`; restliche plattdeutsche Texte.

## Neu in 1.2.0

- Eingabemethoden (IME) für Chinesisch, Japanisch und Koreanisch im Terminal.
- Screenreader-Unterstützung über die Windows-Bedienungshilfen.
- Beides ist inzwischen auf zwei Rechnern von Hand geprüft.

## Hinweise zum Update

- `workspace.json` und `profiles.json` aus 1.0.x, 1.1.x und 1.2.x können unverändert übernommen werden.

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
- Kitty-Tastaturprotokoll für Programme, die es anfordern.
- Einstellbare Schriftgröße und Transparenz, optionale Hintergrundbilder mit Abdunklung, Aurora-/Phosphor-/Deep-Space-Effekte, Cursor-Schweif und Text-Nachleuchten.

## Download und Start

`TerminalVelocity-1.3.0-Windows-x64.zip` vollständig in einen beschreibbaren Ordner entpacken und `TerminalVelocity.exe` starten. Bitte auch `conpty.dll`, `OpenConsole.exe` und den Ordner `shells` mitnehmen.

Enthalten sind PowerShell 7.6.7, Microsoft ConPTY 1.25.260930003, das Git-Bash-Startskript, eine Sixel-Demo, Dokumentation und Lizenzdateien. Git Bash, OpenSSH und KI-CLIs sind nicht enthalten und werden bei Bedarf separat benötigt. Persönliche Einstellungen, SSH-Schlüssel und Zugangsdaten sind nicht Bestandteil des Pakets.

Die beigefügte `.sha256`-Datei enthält die ZIP-Prüfsumme. `BUILD-INFO.json` im Paket nennt den Quellcommit, die Toolchain, Laufzeitversionen und die Prüfsummen der enthaltenen Dateien.

## Bekannte Grenzen

- SSH- und WinRM-Verbindungen wurden mit echten Servern praktisch geprüft; die automatisierten Verbindungstests arbeiten weiterhin ohne Remote-Server.
- Native Dateidialoge, Explorer-Ablage, direktes Bildöffnen per Rechtsklick und Grafiktreiberverhalten sind noch nicht vollständig im sichtbaren Fenster geprüft.
- Neue Terminalausgaben werden vom Screenreader nicht automatisch vorgelesen.
- Beim Kitty-Tastaturprotokoll werden alternative Tastenbelegungen (Flag 4) nicht gemeldet.
- Emoji erscheinen schwarz-weiß; farbige Emoji kann der Renderer nicht darstellen.
- Fenster-, Layout- und Schriftgrößenänderungen löschen Terminalbilder. Sixel ist keine vollständige VT340-Emulation; Kitty-Grafikprotokoll, Bildzoom und Bildexport fehlen.
- Angezeigte Dateipfade werden aus Terminaltext erkannt. Mehrdeutige oder abgeschnittene Namen können eine manuelle Dateiauswahl erfordern. Remote-Pfade werden nicht als lokale Dateien geöffnet.
- Die plattdeutsche Übersetzung folgt ravensbergisch-lippischer Schreibung; Platt ist nicht genormt, Korrekturen sind willkommen. Release Notes und README gibt es nur auf Hochdeutsch.
- Workspace und Projektprofile speichern keine laufenden Prozesse, Ausgaben oder KI-Chats. Der Editor bietet keine Wiederherstellung nach einem erzwungenen Prozessabbruch.

## Prüfung

Der Release-Stand hat den Windows-CI-Ablauf auf GitHub Actions (Windows Server 2022, Rust 1.89.0) bestanden: Formatierung, `clippy` mit und ohne Feature `test-tools` ohne Warnungen, Abgleich des Vendor-Codes mit den crates.io-Originalen, 148 automatisierte Tests, Release-Build, fünf PTY-Prüfungen mit echten PowerShell-, CMD- und Git-Bash-Sitzungen und die Prüfung, dass die ausgelieferte EXE keine Testmodi enthält. Neu ist ein Test, der das Kitty-Tastaturprotokoll durch die gebündelte ConPTY prüft: Anfrage des Programms, Umschalt+Enter als `CSI 13;2u` und Zurücksetzen. Umschalt+Enter in einer KI-CLI, Eingabemethoden und Screenreader wurden zusätzlich von Hand geprüft. Einzelheiten stehen im mitgelieferten `VERIFICATION.md`.

Die vollständige Bedienung ist in der README des Release-Tags dokumentiert: https://github.com/kolkrabeofdoom/TerminalVelocity/blob/v1.3.0/README.md

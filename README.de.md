# Metra

[English](README.md) · [简体中文](README.zh-CN.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [Français](README.fr.md) · **Deutsch** · [Русский](README.ru.md)

## Überblick

**Die Nutzung Ihrer KI-Codingtools auf einen Blick.**

Kontingente, Token und Kosten von Cursor, Codex, Claude Code und Antigravity CLI (`agy`) auf dem Desktop im Blick behalten. Für **macOS, Windows und Linux**.

- **Immer im Blick.** Blase frei verschieben, am Rand andocken oder die Statusleiste nutzen.
- **Alle Tools im Überblick.** Verfügbare Kontingente, Rücksetzzeiten und Nutzung schnell prüfen.
- **Nach Ihren Wünschen.** Reihenfolge, Beschriftungen, Farben und Intervalle anpassen. Sieben Sprachen mit automatischer Erkennung.

Die Desktop-Oberfläche verwendet GPUI und GPUI Kit ohne WebView-Laufzeit.

| Nutzungsdetails | Anzeigeeinstellungen |
| :---: | :---: |
| <img src="docs/assets/readme/usage-demo.png" alt="Nutzungsdetails" width="320"> | <img src="docs/assets/readme/settings-demo.png" alt="Anzeigeeinstellungen" width="320"> |

Aktuelle Oberfläche mit simulierten Daten, ohne echte Kontoinformationen. Verfügbare Daten hängen vom Anbieter und der Anmeldung ab.

## Erste Schritte

**[Neueste Version herunterladen](https://github.com/eyotang/Metra/releases/latest)**

| System | Datei | Installation |
| --- | --- | --- |
| macOS | `*-macos-universal.dmg` | DMG öffnen und Metra nach Applications ziehen. |
| Windows x64 | `*-windows-x64-setup.exe` | Installer starten oder die portable EXE verwenden. |
| Linux x64 | `*-linux-x64.deb` | Mit `sudo apt install ./Metra-*-linux-x64.deb` installieren. |

Unter macOS nach dem Verschieben nach Applications vor dem ersten Start ausführen, um das Quarantäneattribut zu entfernen:

```sh
sudo xattr -dr com.apple.quarantine /Applications/Metra.app
```

Beim Wechsel von einer Ad-hoc-signierten Version zu einer mit Developer ID signierten Version kann der Schlüsselbund erneut um Erlaubnis bitten. Wählen Sie für Metra **Immer erlauben**, damit spätere Versionen desselben Entwicklerteams auf diesen Eintrag zugreifen können.

Metra sucht beim Start nach installierten Tools. Klicken Sie in den **Einstellungen** neben dem Tool auf **Anmelden** und folgen Sie den Anweisungen. Metra prüft die Anmeldung anschließend automatisch. Nach der Installation eines neuen Tools klicken Sie auf **Tools suchen**.

Die Nutzungsübersicht zeigt alle Tools, bei denen Sie angemeldet sind. Metra fügt jedes Tool nur einmal hinzu. Reihenfolge, Beschriftung und Farbe bleiben auch nach Abmeldung oder Deinstallation erhalten.

Wählen Sie unter **Einstellungen → Anbieteranzeige** die Tools aus, die in der Blase und der Statusleiste erscheinen sollen. Metra erkennt ausgeblendete Tools weiterhin automatisch und zeigt sie in der Nutzungsübersicht an. Ihre Auswahl bleibt nach einem Neustart erhalten.

Klicken Sie auf die Blase, um die Nutzung zu sehen. Für genaue Cursor-Daten die **Cursor-Kompatibilität** in den Einstellungen aktivieren und dem Lesen lokaler Zugangsdaten zustimmen.

Ziehen Sie die Blase an die gewünschte Stelle, unter Windows auch auf einen anderen Monitor. Standardmäßig gleitet sie beim Loslassen zum Rand des aktuellen Monitors und klappt ein. Wenn Sie **Automatisch andocken** ausschalten, bleibt es auch nach einem Neustart deaktiviert.

Sprache, Aktualisierungsintervall und Autostart in den Einstellungen ändern. Das Schließen eines Panels lässt Metra weiterlaufen; über Einstellungen oder Tray-Menü beenden.

Metra sucht beim Start und anschließend täglich nach Updates, solange es läuft. Dazu lädt es die Update-Datei `/metra/latest.json` von Cloudflare. Schlägt der Abruf fehl, lädt es dieselbe Datei von GitHub Releases. Scheitern beide Anfragen, versucht es Metra nach 5, 10 und 20 Minuten erneut und hält längere Wartezeiten ein, die der Server vorgibt. Scheitern alle drei Versuche, folgt die nächste automatische Prüfung nach 24 Stunden.

Bei automatischen Prüfungen weist Metra nur mit einem Punkt auf der Blase, einem Eintrag im Tray-Menü und einem Banner auf neue Versionen hin. Klicken Sie in der Nutzungsübersicht auf **Nach Updates suchen**, um verfügbare Updates sofort herunterzuladen. Fortschritt und Geschwindigkeit sehen Sie direkt dort. Ist Metra aktuell, erscheint am unteren Rand sechs Sekunden lang ein Hinweis.

Nach der Signaturprüfung aktualisieren Sie die installierte Version für Windows x64 mit **Jetzt neu starten**. Unter macOS und Linux x64 wählen Sie **Paket öffnen**, um die DMG- oder DEB-Datei im Ordner „Downloads“ zu öffnen und die Installation manuell abzuschließen. Bei der portablen Version für Windows x64 finden Sie die neue EXE-Datei über **Im Ordner anzeigen** in „Downloads“. Mit **Abbrechen** verwerfen Sie das Update. Fehlt ein passendes signiertes Paket, öffnet Metra die Release-Seite auf GitHub.

[Linux-Einrichtung](docs/linux.md) · [Omarchy-Widget](integrations/omarchy/README.md)

## Entwickeln und beitragen

**Node.js 24+**, **stabiles Rust** und die folgenden Systemtools installieren. Repository forken, eigenen Fork klonen und im Stammverzeichnis ausführen:

| System | Werkzeuge |
| --- | --- |
| macOS | Xcode-Kommandozeilenwerkzeuge |
| Windows | Visual Studio C++ Buildtools, Windows SDK |
| Linux | Clang, CMake, pkg-config, Fontconfig, XKB, Wayland, Vulkan; X11/XWayland |

```sh
npm ci
npm run dev
```

Vor dem Einreichen einer PR:

```sh
npm run check
npm test
npm run test:ui
```

UI: `desktop-gpui/src/`; Datenerfassung: `src/providers/`; Aktualisierung: `src/service.rs`. `METRA_CONFIG_DIR` trennt Testeinstellungen von Ihren eigenen.

Metra ruft die Antigravity-Kontingente mit `agy usage --json` ab. Um eine bestimmte `agy`-Datei zu verwenden, `METRA_AGY_PATH` auf den vollständigen Pfad zur ausführbaren Datei setzen.

Jede PR auf ein Problem beschränken und Problem, Änderung und Prüfung beschreiben. Bei UI-Änderungen Screenshots beifügen; betroffene Übersetzungen und README-Dateien in allen sieben Sprachen aktualisieren.

Unter macOS speichert Metra das importierte Cursor-Anmeldetoken in einem eigenen Systemschlüsselbund-Eintrag und im Arbeitsspeicher. Bei Tokenänderungen oder fehlgeschlagener Authentifizierung wird es erneut importiert; beim Abmelden von Cursor oder Deaktivieren des Kompatibilitätsmodus wird der Cache gelöscht. Cursors Entschlüsselungsschlüssel wird nicht kopiert; Zugangsdaten erscheinen weder in Einstellungsdateien noch in Protokollen.

Cursor-Nutzungsdaten verwenden bevorzugt die CLI-Anmeldung und bei fehlenden oder abgelehnten Zugangsdaten die Desktop-App. Unter Windows entschlüsselt Metra das Token der Desktop-App mit dem aktuellen Windows-Konto. Schlägt die Entschlüsselung fehl, zeigt Metra den Fehler an und behält die zuletzt erfolgreich abgerufenen Nutzungsdaten.

Lokale macOS-Installation: einmal `npm run setup:local-signing`, danach `npm run build` und `npm run install:local`. Verwenden Sie bei Updates dieselbe Signaturidentität, damit der Schlüsselbundzugriff an Metra gebunden bleibt.

[Referenz für Build, Pakete und Kollektor](docs/development.md) · [Issues](https://github.com/eyotang/Metra/issues) · [Pull requests](https://github.com/eyotang/Metra/pulls)

[MIT-Lizenz.](LICENSE)

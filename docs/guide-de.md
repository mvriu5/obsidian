# Obsidian 0.30.0

Eigenständiger Rust-Server für Minecraft Java 26.4.1 (Protokoll 779). Ziel ist klassisches PvP mit einem modernen Client. Spielmodi bleiben Plugins. Beim Beitritt startet ihr in der schwebenden Lobby Astral Court. Spieler starten ohne Kit. Zum Spielen braucht man keine Befehle.

## Lokal starten

1. Einen laufenden Vorgänger in seiner Konsole mit `stop` beenden. `Start.cmd` öffnet `obsidian-0.30.exe` aus dem Projektordner. Fehlt die Datei, nutzt das Skript Cargo.
2. In Java 26.4.1 direkt mit `127.0.0.1:25565` verbinden. Standardmäßig gibt es 16 Plätze.
3. Mit `/obsidian help` oder Tab die verfügbaren Befehle anzeigen. Die Konsole mit `obsidian stop` sauber schließen.

`obsidian.toml` steuert den Server. Oberhalb von `[network]` sind `view_distance = 5` (2 bis 12), `operators = ["Spielername"]`, `pvp` und `reach` möglich. Bei leerer Operatorliste und `local_admin = true` erhält im lokalen Offline-Test der erste Spieler einer leeren Sitzung Adminrechte. Namen sind dort ungeprüft. Keine Tunnel oder Portfreigaben verwenden. Änderungen am Netzwerk und an der Sichtweite benötigen einen Neustart.

## Dashboard

Nach dem Start über Start.cmd ist die [lokale Verwaltung](http://127.0.0.1:8766/) verfügbar. Ein Klick auf ein Match öffnet die Arenakarte mit Positionen, Blickrichtungen und Kampfwerten. Über die Spielerköpfe gelangst du zu Inventar, Nachrichten und Moderation. Unter Performance kannst du 30, 60 oder 120 Sekunden vergleichen.

Das Dashboard ist in der EXE enthalten. Lokale Benutzer und Programme können ohne Passwort auf die Verwaltung zugreifen. Gib den Port nicht über einen Tunnel oder Proxy frei. Mit `dashboard_port = 0` unter `[network]` deaktivierst du die Oberfläche beim nächsten Start.

Nur das optionale Practice Lab benötigt Node.js ab Version 22. Beende ein separat geöffnetes Lab zuerst. Die Testumgebung läuft getrennt auf Port 25566 und wird erst über **Test starten** im Kopfbereich gestartet. Beim normalen Serverstart werden keine Testspieler verbunden.

## Astral Court

Mit `enabled = true` und `lobby = true` unter `[practice]` startet jeder Beitritt am zentralen Weg mit Blick zum Amethyst. Die Lobby wird beim Start erzeugt, die bisherige Welt bleibt erhalten. PvP und Bauen sind in der Lobby deaktiviert. Wer von einer Insel fällt, kehrt zum Spawn zurück. Das Inventar bleibt beim erneuten Beitritt erhalten. Nach einem Duell geht es zur vorherigen Position zurück. Mit `lobby = false` und einem Neustart wird beim Beitritt wieder die gespeicherte Weltposition verwendet.

## Practice

![Citadel, Oasis und Glacier](images/practice.svg)

Für ein schnelles 1v1 geben beide Spieler `/queue classic` ein. Jedes der 14 Kits hat eine eigene Warteschlange.

| Kit | Ziel und Ausrüstung |
| --- | --- |
| `classic` | Mit Eisenausrüstung, Angel und Bogen kämpfen. |
| `nodebuff` · `combo` | Heiltränke und Enderperlen nutzen oder mit goldenen Äpfeln kämpfen. |
| `boxing` | Als Erster 100 Treffer landen. |
| `sumo` · `stickfight` | Den Gegner mit der Faust oder einem Stock von der Plattform Dohyo stoßen. |
| `soup` · `gapple` | Mit Pilzsuppe oder Goldäpfeln heilen. |
| `archer` · `pearlfight` | Mit dem Bogen auf Abstand bleiben oder mit Enderperlen die Distanz überbrücken. |
| `bedfight` · `fireballfight` | Die rosa Wolle am gegnerischen Stützpunkt abbauen. Danach kann das gegnerische Team nicht mehr respawnen. FireballFight ergänzt vier Feuerkugeln. |
| `bridge` | Die gegnerische 3×3-Zielfläche betreten. Nach jedem Punkt starten beide Seiten erneut. Wer zuerst fünf Punkte erzielt, gewinnt. |
| `builduhc` | Bauen, Wasser und Lava einsetzen und Heilung einteilen. |

**BuildUHC** startest du mit `/queue builduhc` oder `/duel Alex builduhc`. Nach dem Countdown kannst du bis zu fünf Blöcke über dem Boden bauen, eigene und gegnerische Blöcke abbauen sowie Wasser und Lava setzen und aufnehmen. Boden und Mauern sind geschützt. Nach jedem Duell wird die Arena zurückgesetzt. Es gibt keine natürliche Heilung. Sechs Goldäpfel regenerieren jeweils zwei Herzen, drei als Golden Head benannte Goldäpfel jeweils vier Herzen über zehn Sekunden.

Mit `/duel Alex nodebuff` forderst du Alex direkt heraus. Alex hat 30 Sekunden für `/accept` oder `/deny`. Bei mehreren Anfragen den Namen anhängen. `/leave` verlässt die Warteschlange oder gibt das laufende Duell auf. `/practice` zeigt die Hilfe und `/kits` die verfügbaren Kits.

![Highlands, Zenith und Ember](images/extra-maps.svg)

Die Standardwerte für Rückstoß sind horizontal und vertikal jeweils 0,34 plus 0,20 und 0,02 beim Sprint. Eine Angel stößt beim Treffer mit 0,37 horizontal und 0,29 vertikal weg. Einholen entfernt nur den Haken. Der Countdown läuft synchron zur Freigabe des Kampfes.

Der Standardtext `Obsidian Practice` unter `network.motd` aktiviert die zweizeilige Serveranzeige. Eigener Text ersetzt sie. Das Symbol wird beim Kompilieren aus `server-icon.png` eingebettet.

Nach einem Sieg bleibt die Arena für 50 Ticks (bei 20 TPS 2,5 Sekunden) reserviert. Drei Partikelraketen steigen um den Sieger auf. Mit deaktivierten Partikeln bleibt die Feier ausgeblendet. Mit `/leave` geht es sofort zurück. Die Lobby wird in Gruppen von bis zu vier Chunks pro Tick übertragen.

Mit `/vote Sakura`, `/vote Reef` und `/vote Eclipse` kannst du die neuen Karten wählen. Für Sumo, StickFight und Zielmodi gelten weiter die festen Arenen.

In der Lobby stehen Unranked, Ranked, Zuschauen, Kit-Editor und Mein Profil bereit. In der Warteschlange bleibt nur der rote Farbstoff in Slot 5. Mit `/editor classic` öffnest du den Editor. Sortiere im Inventar mit E ganze Stapel und bewege dich, um zu speichern.

Mit `/duel Alex` wählst du ein Kit. Der Gegner klickt im Chat auf Annehmen oder schreibt `/duel accept <Name>`. Mit `/msg Alex Text`, `/reply Text` und `/party chat Text` schreibst du privat. `/tag star` wählt einen Namenszusatz, `/trend classic` zeigt den Verlauf, `/replay last` startet die letzte Aufzeichnung.

- `/ranked classic` und `/unranked classic` nutzen getrennte Warteschlangen. Nur Ranked-1v1 verändert die Elo pro Kit ab 1000 Punkten.
- Mit `/vote Ember` stimmst du vor der Paarung ab. Bei Gleichstand entscheidet der Zufall. Sumo und StickFight spielen immer auf Dohyo. BedFight, FireballFight und Bridge nutzen feste Varianten von Highlands und erfordern zwei Seiten.
- `/party invite Alex` und `/party accept` bilden eine Gruppe. Der Leiter startet mit `/party split classic`, `/party ffa combo` oder `/party 2v2 nodebuff`.
- Mit `/hide` blendest du Spieler in der Lobby aus. `/spectate Alex` und `/leave` starten und beenden das Zuschauen.
- `/profile`, `/history` und `/top classic` zeigen Statistik, letzte Duelle und Rangliste. Mehr als zwei Teilnehmer werden nicht individuell gewertet. `/rematch` fordert den letzten Gegner ohne Elo-Einsatz heraus.
- Operatoren abonnieren mit `/obsidian alerts` Hinweise. Diese lösen keine automatischen Strafen aus.

Bis zu 32 Matches erhalten eigene temporäre Arenen. Nach drei Sekunden Countdown beginnt das Duell. Nach zehn Minuten endet es automatisch. Ein Disconnect zählt als Aufgabe. Vor dem Duell vorhandene Gegenstände, Position, Leben und XP werden wiederhergestellt. Die temporären Kits bleiben in der Arena.

Das native Rust-Plugin ist in der mitgelieferten Konfiguration aktiviert. Ohne `[practice]` mit `enabled = true` bleibt es deaktiviert. Zum Umschalten neu starten. Die Namen `practice0` bis `practice31` sind bei aktivem Plugin reserviert. Laufende Duelle vor einem Reload abschließen. Das ältere Wasm-Beispiel `duel.wat.example` bitte deaktiviert lassen.

### Rangliste und Saisons

Die ersten fünf gewerteten Duelle pro Kit sind Platzierungsspiele. Die Suche beginnt bei ±100 Elo und erweitert sich alle fünf Sekunden um 100 Punkte. Nach einer Minute entfällt die Elo-Grenze. Eine Paarung zwischen Spielern mit und ohne abgeschlossene Platzierung ist frühestens nach zehn Sekunden möglich. Für die letzten drei Ranked-Gegner der Sitzung gelten mindestens 20 Sekunden Wartezeit.

| Befehl | Wirkung |
| --- | --- |
| `/queue ping 120` | Begrenzt den gegnerischen Ping in Ranked auf 120 ms. Mit 0 deaktivieren. |
| `/queue region eu` | Beschränkt die Suche auf denselben Regionsnamen oder `any`. Das ändert den Standort des Servers nicht. |
| `/queue status` | Zeigt die bisherige und die geschätzte restliche Wartezeit. |
| `/result` | Öffnet die Auswertung des letzten Duells. |
| `/season` und `/rewards` | Zeigen die laufende Saison und verdiente Titel. |

Für einen Saisonwechsel müssen alle Arenen und Warteschlangen leer sein. Erstelle zuerst mit `obsidian backup` eine Sicherung. Der Konsolenbefehl `obsidian season next` archiviert die Statistiken und setzt jedes Kit auf 1.000 Elo zurück. Pro Spieler gibt es einen Titel für das höchstbewertete Kit mit mindestens fünf gewerteten Duellen.

### Freunde und Einstellungen

Mit `/friend add Alex` sendest du dem eingeloggten Spieler Alex eine Anfrage. Alex kann mit `/friend accept <Name>` zustimmen oder mit `/friend deny <Name>` ablehnen. `/friends` zeigt Freunde und offene Anfragen. Zum Entfernen dient `/friend remove Alex`.

Mit `/settings particles off` blendest du Partikel aus. Für `scoreboard`, `requests` und `portals` gelten ebenfalls `on` und `off`. Mit `/effect hearts` wählst du einen Effekt für Kills. Weitere Werte sind `spark`, `portal`, `cloud` und `none`.

### Practice Lab

Das [Practice Lab](../tools/lab/README.md) benötigt Node.js 22 oder neuer und `obsidian-0.30.exe` im Projektordner. `Start-Lab.cmd` öffnet das Dashboard unter `http://127.0.0.1:8767` und startet eine leere Testinstanz in einem eigenen temporären Ordner. Starte über **Test starten** eine Serie. Das Banner zeigt den Fortschritt und ermöglicht den Abbruch. Öffne unter **Matches** ein Duell und wähle **3D-Kamera**. Ziehen dreht die Ansicht. Über die Spielerauswahl kannst du einem Kämpfer folgen. **Freie Kamera** in derselben Auswahl löst dich vom Kampf: W, A, S, D zum Fliegen, Leertaste hoch, Umschalt runter, Mausrad für das Tempo. Auf dem Handy erscheinen Tasten, zwei Finger zoomen. Gesetzte Blöcke, Flüssigkeiten und Geschosse sind live zu sehen. Füge einzelne Testspieler über **Spieler → Testspieler** hinzu oder verbinde deinen Java-Client mit `127.0.0.1:25566`. Der Online-Test belegt denselben Port. Starte die beiden Werkzeuge getrennt.

Lass den Tab bei einer Aufnahme sichtbar, damit keine Messlücken entstehen. Ein Replay zeigt beobachtete Zustände, während die Live-Instanz weiterläuft. Exportierte Clips enthalten Spielernamen und Protokollauszüge. Mit **Strg+C** in der Lab-Konsole stoppst du Dashboard und Testinstanz.

## Im Spiel

| Befehl | Wirkung |
| --- | --- |
| `/obsidian help`, `stats`, `version`, `ping` | Öffentliche Befehle und Practice funktionieren direkt. Für die folgenden Admin-Befehle gilt der Präfix `/obsidian`. |
| `performance`, `worlds`, `entities`, `plugins` | Diagnose für Operatoren |
| `debug movement`, `debug damage`, `debug packets` | Diagnose umschalten |
| `combat`, `combat profile legacy` | Werte anzeigen oder Profil wählen. `default` lädt die globale Konfiguration. |
| `combat knockback horizontal 0.4` | Rückstoß ändern. Weitere Optionen sind `vertical` und `sprint`. |
| `combat reach 3.0` | Reichweite von 1 bis 6 Blöcken einstellen |
| `combat debug`, `hitbox debug` | Trefferprotokoll bzw. Trefferboxen einblenden |
| `reload` | Konfiguration, Zugriff und Plugins neu laden. Temporäre Kampfwerte verfallen. |

Kampfwerte per Befehl gelten für alle Welten und Kits bis zum Reload oder Neustart. Dauerhafte Einstellungen stehen unter `[combat]`. Der Server prüft Bodenkontakt und Fallhöhe. Ein normaler Sprung über eine Kante von zwei oder drei Blöcken bleibt schadensfrei. Vier Blöcke kosten im Test einen Lebenspunkt.

## Serverkonsole

Alle folgenden Zeilen beginnen mit `obsidian`, ohne Schrägstrich. Eckige Klammern kennzeichnen optionale Angaben. Jede Alternative mit `|` ist ein eigener Befehl.

```text
obsidian list | stats | version | performance | plugins | reload | save | stop
obsidian worlds
obsidian create NAME [void]
obsidian spawn WORLD X Y Z
obsidian border WORLD RADIUS
obsidian move PLAYER WORLD
obsidian remove NAME
obsidian template WORLD NAME
obsidian reset WORLD TEMPLATE
obsidian import WORLD RX RZ
obsidian export WORLD RX RZ
obsidian give PLAYER ITEM [COUNT]
obsidian enchant PLAYER TYPE LEVEL
obsidian sword PLAYER
obsidian kick PLAYER
obsidian whitelist on | off
obsidian whitelist add NAME | remove NAME
obsidian ban NAME | unban NAME
```

`access.toml` enthält `enabled`, `whitelist` und `banned`. Ein Bann hat Vorrang. Spielchat wird vom Server als Systemnachricht innerhalb der jeweiligen Welt verteilt.

## Spielerprofile und PvP

Inventar, Rüstung, Nebenhand, ausgewählter Slot, Gegenstandsdaten, Leben, Hunger, Sättigung, Erschöpfung und XP landen in `worlds/players`. Beim Verlassen, Speichern und sauberen Stoppen schreibt Obsidian die Profile. Alle 60 Sekunden läuft zusätzlich ein automatischer Speichervorgang. Bei einem Wiederbeitritt werden offene Crafting-Gitter und Cursor zurück ins Inventar gelegt. Überzählige Gegenstände landen am Spawn. Ein beschädigtes Profil verhindert den Beitritt und bleibt zur Reparatur erhalten. Nach dem Tod bleiben die Gegenstände erhalten, XP gehen verloren. Welt, Position und Blickrichtung werden gespeichert. Nach dem Tod oder bei unsicherer Position wird der Spawn verwendet. Laufende Effekte und Spielmodus-Fortschritt sind nicht Teil des Profils.

Direkte Offline-Verbindungen nutzen die vom Client gelieferte UUID und den kleingeschriebenen Namen. Diese Werte sind ungeprüft. Kontowechsel oder geänderte UUIDs führen zu anderen Profilen. Direkte Online-Anmeldung und mit Velocity weitergeleitete Profile verwenden die UUID in einem getrennten Bereich. Im Betrieb muss ein vertrauenswürdiger Proxy die Konten prüfen. Zum Sichern den Server sauber stoppen und den gesamten Ordner `worlds` kopieren.

Der Grundrückstoß wirkt entlang der Verbindung zwischen den Spielern. Sprint- und Verzauberungsbonus folgen der Blickrichtung. `/obsidian combat debug` zeigt die Entfernung bis zum Schnittpunkt mit der Trefferbox, die berücksichtigte Latenz in ms, HP-Verlust und Impuls. Gleich starke Treffer innerhalb des Schutzfensters erzeugen keinen zusätzlichen Impuls. Für einen Spieltest erst mit und dann ohne Sprint schlagen, danach seitlich ausweichen und die Trefferboxen mit `/obsidian hitbox debug` vergleichen.

### PvP mit zwei Spielern abstimmen

Beide Spieler beginnen auf ebener Fläche mit gleicher Ausrüstung. Aktiviert die beiden Debug-Anzeigen und wiederholt jeden Versuch fünfmal pro Spieler. Tauscht danach die Rollen.

| Versuch | Worauf achten? |
| --- | --- |
| Ein Schlag aus dem Stand, dann einer im Sprint | Abstand, HP-Verlust und Impuls vor und nach dem Sprint vergleichen |
| Nach dem ersten Treffer W kurz loslassen, anschließend mit kurzem S-Tap wiederholen | Prüfen, wann der Sprintbonus zurückkehrt |
| Seitlich am Ziel vorbeilaufen und an der Trefferboxkante schlagen | Bei auffälligen Treffern Entfernung und Latenz notieren |
| Gleichzeitig schlagen, danach mit geblocktem Schwert wiederholen | Für beide Spieler Schaden und Rückstoß vergleichen |

Ändert zwischen den Durchgängen nur einen Kampfwert. Haltet fest, bei welchem Ping ein Treffer zu spät oder zu stark wirkte. Mit `/obsidian reload` stellt ihr die gespeicherten Werte wieder her.

## Spielmechanik

Für die Luftwerte gibt es `air_vertical` und `air_horizontal`. Beide übernehmen ohne Angabe den Bodenwert. Die Reibung lässt sich über `friction_horizontal` und `friction_vertical` getrennt einstellen. `attacker_slowdown` bestimmt die verbleibende horizontale Geschwindigkeit beim Bonustreffer. `sprint_reset` steuert den Sprint-Reset. Das [Beispiel für eine einzelne Welt](../README.md#tune-one-world) zeigt die Konfiguration. Die bisherige flache Schreibweise bleibt gültig.

Truhen, Trichter und Öfen speichern ihre Inhalte unter `worlds/containers.json`. Vor dem Zurücksetzen oder Importieren den gesamten Weltordner sichern. Vorlagen enthalten nur Blöcke. Der Amboss unterstützt Umbenennen und ausgewählte Reparaturen für eine Erfahrungsstufe. Zwei nebeneinander platzierte Truhen teilen sich 54 Plätze. Jede Hälfte speichert ihren Inhalt separat. Trichter ziehen und schieben alle acht Ticks je ein Item, sammeln Drops ein und lassen sich mit einem direkt angrenzenden Redstoneblock sperren. Komplette Redstoneschaltungen fehlen noch.

### Rezepte

Obsidian liest beim Start die lokale Client-JAR von Java 26.4.1. Die Suche beginnt mit `OBSIDIAN_JAVA_JAR`, danach folgen `data/26.4.1.jar` und der Standardordner des Launchers. Die Konsole zeigt die geladenen Rezepte an. Ohne JAR bleibt die kleinere eingebaute Auswahl verfügbar.

Die lokale Datei liefert 848 Rezepte mit festem Muster, 375 ohne feste Anordnung und 73 Ofenrezepte. Zutaten-Tags, gespiegelte Muster und zurückgegebene Eimer oder Flaschen werden berücksichtigt. Alle 1.686 Item-IDs sind bekannt. Spezialrezepte, weitere Arbeitsstationen, das Rezeptbuch im Client und einzelne Itemfunktionen sind noch unvollständig.

## Welten und Daten

`worlds/obsidian.json` enthält Blockänderungen, Spawnpunkte und Daten zu erstellten Welten. Der Server speichert regelmäßig, bei `obsidian save` und beim sauberen Stoppen. Konfigurierte Instanzen werden über `[instances.NAME]` mit `radius = 1024` und optional `void = true` eingerichtet. Eine Void-Welt hat eine Startinsel. Vor dem Entfernen einer Welt alle Spieler verschieben und die Daten sichern.

Vorlagen enthalten Blöcke. Reset und Import erfordern eine Welt ohne Spieler. Beide überschreiben die letzte automatische Blockkopie `worlds/template-before-reset.json`. Für dauerhafte Kopien eigene Vorlagennamen verwenden.

Import und Export nutzen `worlds/r.RX.RZ.mca` mit Regionskoordinaten. Import ersetzt die Blockänderungen der Region. Export benötigt einen freien Dateinamen. Nur mit Kopien arbeiten. Unterstützt wird eine Teilmenge moderner Anvil-Abschnitte ab 1.18 im Bereich Y 64 bis 319. Unbekannte Materialien können zu Stein werden. Keine vollständige Übernahme von Blockzuständen, Entitäten, Blockentitäten, externen Chunks oder LZ4.

## Plugins und Netzwerk

`plugins/API.md` beschreibt die 17 Ereignisse, Befehle, Berechtigungen, Timer, Daten und Oberflächen. Zum Ausprobieren `plugins/welcome.wat.example` als `plugins/welcome.wat` kopieren, neu laden und `/obsidian welcome Hallo` eingeben. `duel.wat.example` ist ein optionaler Spielmodus. Dateien mit `.example` bleiben inaktiv.

Standard ist lokaler Offline-Betrieb. Für den direkten Online-Modus ist unter `[network]` die Einstellung `online_mode = true` vorgesehen. Die Anmeldung nutzt eine verschlüsselte Verbindung und die Profilprüfung beim Sitzungsdienst. Alternativ ist für Velocity Modern Forwarding v1 auf demselben Rechner ein lokales Backend mit `online_mode = false`, `local_admin = false` und der Umgebungsvariable `OBSIDIAN_VELOCITY_SECRET` ab 16 Bytes vorgesehen. Das Geheimnis muss mit dem Proxy übereinstimmen. Velocity 4.4.1 wurde auf dem lokalen Rechner mit zwei Testclients und einem temporären Geheimnis im Offline-Testbetrieb geprüft. Die Kontoprüfung beim Sitzungsdienst mit echten Spielern steht aus. Kein freigegebener öffentlicher Betrieb.

`Test-Online.cmd` startet eine getrennte Welt im Ordner `online-test` für zwei lokale Java-Clients auf `127.0.0.1:25566`. Dieser Server verlangt die direkte Anmeldung mit einem gültigen Konto. Die normale Konfiguration bleibt unverändert. Mit `obsidian stop` schließen.

## Entwicklungsstand und Tests

Das [Prüfprotokoll für eine öffentliche Beta](beta-readiness.md) dokumentiert die noch erforderlichen Nachweise. Dazu gehören die Anmeldung mit echten Konten, eine Wiederherstellung aus dem Backup und Spieltests mit Menschen.

Ziel sind 20 TPS. `performance` zeigt Messwerte. Die zentrale Spielschleife nutzt räumliche Abfragen und kann größere Projektilgruppen parallel verarbeiten. Absturzberichte liegen in `crash-reports`. Der mitgelieferte Build ist ein Entwicklungsbuild.

Die Simulation unterstützt unter anderem Stufen, Leitern, Spinnweben, Eis, Schleim, Heu und Soul Sand. Wasser und Lava breiten sich in aktiven Welten in begrenzten Schritten aus, reagieren bei Kontakt und berücksichtigen Höhenunterschiede. Sand und Kies fallen blockweise. Das ist eine Annäherung. Vollständige Vanilla-Parität bei Blockausrichtungen, Strömungen, Feuer, Licht, Rezepten und Spielerbewegung ist noch nicht erreicht. Die begehbare Grundschicht bleibt geschützt. Das PvP-Gefühl muss mit echten Spielern abgestimmt werden.

Mit Rust und Node.js im Projektordner ausführen. Die Netzwerktests starten separate Testserver.

```powershell
cargo test --workspace --locked
cargo build --locked
cargo clippy --workspace --locked --all-targets
node tools/check.mjs target/debug/obsidian.exe
node tools/plugin-test.mjs target/debug/obsidian.exe
node tools/terrain-test.mjs target/debug/obsidian.exe
node tools/container-test.mjs target/debug/obsidian.exe
node tools/automation-test.mjs target/debug/obsidian.exe
node tools/practice-test.mjs target/debug/obsidian.exe
node tools/lobby-test.mjs target/debug/obsidian.exe
node tools/social-test.mjs target/debug/obsidian.exe
node tools/verify-server.mjs target/debug/obsidian.exe 10 45
node tools/persistence-test.mjs target/debug/obsidian.exe
node tools/velocity-test.mjs target/debug/obsidian.exe
node tools/online-test.mjs target/debug/obsidian.exe
# Optional mit eigener Velocity-JAR und passendem Java
node tools/proxy-test.mjs target/debug/obsidian.exe "C:\Pfad\velocity.jar"
```

## Sicherungen

Die Konsole erstellt mit `obsidian backup` einen Snapshot. Auch beim regulären Stoppen wird gesichert. Die letzten sieben Sicherungen enthalten die Welt, Konfiguration, Zugriffsregeln und bei aktivem Practice die SQLite-Datenbank. Kopien zusätzlich extern aufbewahren. Mit `node tools/restore.mjs --help` die Prüfung und Wiederherstellung in einen neuen Ordner aufrufen. Server und Plugins separat in passender Version ergänzen.

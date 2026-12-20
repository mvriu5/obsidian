# Obsidian 0.16.0

Eigenständiger Rust-Server für Minecraft Java 26.4.1 (Protokoll 779). Ziel ist klassisches PvP mit einem modernen Client. Spielmodi bleiben Plugins. Beim Beitritt startet ihr in der schwebenden Lobby Astral Court. Spieler starten ohne Kit. Zum Spielen braucht man keine Befehle.

## Lokal starten

1. Einen laufenden Vorgänger in seiner Konsole mit `stop` beenden. `Start.cmd` öffnet `obsidian-0.16.exe` aus dem Projektordner. Fehlt die Datei, nutzt das Skript Cargo.
2. In Java 26.4.1 direkt mit `127.0.0.1:25565` verbinden. Standardmäßig gibt es 16 Plätze.
3. Mit `/obsidian help` oder Tab die verfügbaren Befehle anzeigen. Die Konsole mit `obsidian stop` sauber schließen.

`obsidian.toml` steuert den Server. Oberhalb von `[network]` sind `view_distance = 5` (2 bis 12), `operators = ["Spielername"]`, `pvp` und `reach` möglich. Bei leerer Operatorliste und `local_admin = true` erhält im lokalen Offline-Test der erste Spieler einer leeren Sitzung Adminrechte. Namen sind dort ungeprüft. Keine Tunnel oder Portfreigaben verwenden. Änderungen am Netzwerk und an der Sichtweite benötigen einen Neustart.

## Astral Court

Mit `enabled = true` und `lobby = true` unter `[practice]` startet jeder Beitritt am zentralen Weg mit Blick zum Amethyst. Die Lobby wird beim Start erzeugt, die bisherige Welt bleibt erhalten. PvP und Bauen sind in der Lobby deaktiviert. Wer von einer Insel fällt, kehrt zum Spawn zurück. Das Inventar bleibt beim erneuten Beitritt erhalten. Nach einem Duell geht es zur vorherigen Position zurück. Mit `lobby = false` und einem Neustart wird beim Beitritt wieder die gespeicherte Weltposition verwendet.

## Practice

![Citadel, Oasis und Glacier](images/practice.svg)

Für ein schnelles 1v1 geben beide Spieler `/obsidian queue classic` ein. Die Warteschlangen sind pro Kit getrennt. Zur Auswahl stehen `classic` mit Eisenausrüstung, Angel und Bogen, `nodebuff` mit Heiltränken und Enderperlen sowie `combo` mit kürzerer Trefferimmunität.

**BuildUHC** startest du mit `/obsidian queue builduhc` oder `/obsidian duel Alex builduhc`. Nach dem Countdown kannst du bis zu fünf Blöcke über dem Boden bauen, eigene und gegnerische Blöcke abbauen sowie Wasser und Lava setzen und aufnehmen. Boden und Mauern sind geschützt. Nach jedem Duell wird die Arena zurückgesetzt. Es gibt keine natürliche Heilung. Sechs Goldäpfel regenerieren jeweils zwei Herzen, drei als Golden Head benannte Goldäpfel jeweils vier Herzen über zehn Sekunden.

Mit `/obsidian duel Alex nodebuff` forderst du Alex direkt heraus. Alex hat 30 Sekunden für `/obsidian accept` oder `/obsidian deny`. Bei mehreren Anfragen den Namen anhängen. `/obsidian leave` verlässt die Warteschlange oder gibt das laufende Duell auf. `/obsidian practice` zeigt die Hilfe und `/obsidian kits` die verfügbaren Kits.

![Highlands, Zenith und Ember](images/extra-maps.svg)

Öffne mit dem Netherstern oder `/obsidian menu` das Menü. Belegte Hotbar-Plätze bleiben erhalten. Mit `/obsidian editor classic` kannst du zwei Plätze tauschen und speichern. Die drei NPCs öffnen Menü, Rangliste und Profil.

- `/obsidian ranked classic` und `/obsidian unranked classic` nutzen getrennte Warteschlangen. Nur Ranked-1v1 verändert die Elo pro Kit ab 1000 Punkten.
- Mit `/obsidian vote Ember` stimmst du vor der Paarung ab. BuildUHC startet ohne Stimme auf Highlands, Combo und NoDebuff auf Zenith oder Ember.
- `/obsidian party invite Alex` und `/obsidian party accept` bilden eine Gruppe. Der Leiter startet mit `/obsidian party split classic`, `/obsidian party ffa combo` oder `/obsidian party 2v2 nodebuff`.
- Mit `/obsidian hide` blendest du Spieler in der Lobby aus. `/obsidian spectate Alex` und `/obsidian leave` starten und beenden das Zuschauen.
- `/obsidian profile`, `/obsidian history` und `/obsidian top classic` zeigen Statistik, letzte Duelle und Rangliste. Mehr als zwei Teilnehmer werden nicht individuell gewertet. `/obsidian rematch` fordert den letzten Gegner ohne Elo-Einsatz heraus.
- Operatoren abonnieren mit `/obsidian alerts` Hinweise. Diese lösen keine automatischen Strafen aus.

Bis zu 32 Matches erhalten eigene temporäre Arenen. Nach drei Sekunden Countdown beginnt das Duell. Nach zehn Minuten endet es automatisch. Ein Disconnect zählt als Aufgabe. Vor dem Duell vorhandene Gegenstände, Position, Leben und XP werden wiederhergestellt. Die temporären Kits bleiben in der Arena.

Das native Rust-Plugin ist in der mitgelieferten Konfiguration aktiviert. Ohne `[practice]` mit `enabled = true` bleibt es deaktiviert. Zum Umschalten neu starten. Die Namen `practice0` bis `practice31` sind bei aktivem Plugin reserviert. Laufende Duelle vor einem Reload abschließen. Das ältere Wasm-Beispiel `duel.wat.example` bitte deaktiviert lassen.

## Im Spiel

| Befehl | Wirkung |
| --- | --- |
| `/obsidian help`, `stats`, `version`, `ping` | Öffentlich. Auch bei allen folgenden Kurzformen steht `/obsidian` vor dem Befehl. |
| `performance`, `worlds`, `entities`, `plugins` | Diagnose für Operatoren |
| `debug movement`, `debug damage`, `debug packets` | Diagnose umschalten |
| `combat`, `combat profile legacy` | Werte anzeigen oder Profil wählen. Auch `default` und `combo` sind verfügbar. |
| `combat knockback horizontal 0.4` | Rückstoß ändern. Weitere Optionen sind `vertical` und `sprint`. |
| `combat reach 3.0` | Reichweite von 1 bis 6 Blöcken einstellen |
| `combat debug`, `hitbox debug` | Trefferprotokoll bzw. Trefferboxen einblenden |
| `reload` | Konfiguration, Zugriff und Plugins neu laden. Temporäre Kampfwerte verfallen. |

Kampfwerte per Befehl gelten in der aktuellen Welt bis zum Reload oder Neustart. Dauerhafte Einstellungen stehen unter `[combat]` beziehungsweise `[instances.NAME]`. Der Server prüft Bodenkontakt und Fallhöhe. Ein normaler Sprung über eine Kante von zwei oder drei Blöcken bleibt schadensfrei. Vier Blöcke kosten im Test einen Lebenspunkt.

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

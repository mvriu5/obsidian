# Obsidian Practice vor einer öffentlichen Beta prüfen

Dieses Prüfprotokoll beschreibt geplante Abnahmetests. Die genannten Grenzwerte sind Vorschläge für die Freigabe. Für jeden Lauf gehören Build-Hash, Rust-Profil, Hardware, Konfiguration ohne Geheimnisse, Uhrzeit und Rohdaten in ein gemeinsames Protokoll. Ein fehlender Nachweis bleibt offen.

## 1. Testbetrieb und Schutz der Spielerdaten

- Den Release-Build in einem separaten Ordner mit Testprofilen und eigener SQLite-Datenbank prüfen. Keine echten Konto- oder Weltdaten in das Lab kopieren. Das [Practice Lab](../tools/lab/README.md) und die Offline-Testserver bleiben auf Loopback.
- Für den vorgesehenen Zugang echte Java-Konten testen. Bei direkter Anmeldung `online_mode = true` verwenden. Bei Velocity die Anmeldung am Proxy prüfen, das Backend auf Loopback halten, `local_admin = false` setzen und das gemeinsame Geheimnis außerhalb des Repositorys verwalten. Direkte Verbindungen ohne gültige Weiterleitung müssen abgelehnt werden.
- Ein Testkonto ohne Rechte und einen ausdrücklich benannten Operator verwenden. Adminbefehle müssen beim Testkonto scheitern. Die erste Verbindung nach einem Neustart darf keine zusätzlichen Rechte erhalten. Bei einem Wechsel des Anmeldemodus die getrennten Profilbereiche beachten.
- Auf der Testinstanz mit `obsidian backup` eine Sicherung erstellen. Mit `node tools/restore.mjs --verify <Sicherungsordner>` prüfen. Gemäß `node tools/restore.mjs --help` in einen **neuen** Ordner wiederherstellen und passende EXE und Plugins ergänzen. Inventar, XP, Rangliste, Verlauf und Zugriff nach einem isolierten Neustart vergleichen. Dauer und Zeitpunkt des letzten wiederherstellbaren Stands dokumentieren.

## 2. Spielabläufe

Mit einem leeren Testprofil starten. Kampf, Lobby und Datenhaltung zuerst mit den vorhandenen [Integrationstests](guide-de.md) prüfen. Anschließend den Kandidaten für die zusätzlichen Kits separat testen.

```powershell
$exe = '.\target\release\obsidian.exe'
node tools/extra-kits-test.mjs $exe --run
node tools/extra-kits-test.mjs $exe --run --boxing
```

Der zweite Lauf enthält den langen Test bis zum hundertsten Boxing-Treffer. Beide Läufe verwenden einen lokalen Testserver mit deaktiviertem Grundrückstoß. Für die Spielgefühl-Prüfung die reguläre Konfiguration verwenden.

| Fall | Zu prüfen |
| --- | --- |
| Warteschlange | Zwei getrennte Kits, Ranked und Unranked, Regions- und Pingfilter, Abbruch, erneutes Einreihen, gleichzeitige Herausforderung |
| Kampfende | Niederlage, Aufgabe, Verbindungsabbruch und Zeitlimit jeweils genau einmal werten. Nach Rückkehr keine Kit-Gegenstände oder Trankeffekte in der Lobby |
| Zuschauer | Beitritt während des Countdowns, unsichtbar für Kämpfer, kein Schaden, kein Itemtransfer, automatischer Rückweg bei Kampfende |
| Ergebnis | Beide Inventare im Ergebnisfenster, Dauer und Elo mit dem Verlauf vergleichen. Alte Klickpakete dürfen keine Gegenstände übertragen |
| Persistenz | Während eines Duells sichern. Nach Neustart ursprüngliches Inventar, Rangliste und Saison prüfen. Keine fremden Arenen oder Platzierungen übernehmen |

## 3. Diagnose bei 500 Verbindungen

Im [bisherigen Kurztest](load-test.md) erreichten 500 lokale Clients den Login. Die Konsolenstatistik überschritt das Zeitlimit. Damit fehlt ein verwertbares Messergebnis für diese Stufe.

1. Dieselbe Release-EXE auf einer freien Testmaschine verwenden. Bei 10 Clients beginnen, dann 50, 100, 250 und zuletzt 500. Vor jeder Erhöhung den vorherigen Lauf auswerten. Je Stufe drei Durchgänge von mindestens 120 Sekunden messen. Den höchsten stabilen Wert im einstündigen Dauertest prüfen.
2. Zuerst eine gemeinsame Welt, anschließend dieselben Parameter mit `--lobby` vergleichen. Sichtweite, Kompression, RAM, CPU-Kerne und parallele Programme festhalten. Loginphase und laufende Simulation getrennt beurteilen.
3. Pro Durchgang JSON und stderr getrennt aufbewahren. Beispiel für eine einzelne Stufe im Projektordner:

```powershell
$clients = 10
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$base = "load-lobby-$clients-$stamp"
node tools/load-test.mjs $exe --clients $clients --seconds 120 --hz 2 --stagger-ms 100 --lobby 2> "$base.log" |
    Set-Content -Encoding utf8 -Path "$base.json"
$code = $LASTEXITCODE
Get-Content -Raw "$base.json" | ConvertFrom-Json |
    Select-Object joined, rampMs, meanTps, meanMspt, actualHz, driverLoopP99Ms, latencyMs, disconnects, cpuPercentOneCore, workingSetMiB, error
if ($code -ne 0) { throw "Stufe fehlgeschlagen. Siehe $base.log" }
```

| Beobachtung | Nächster Vergleich |
| --- | --- |
| Alle Logins erfolgreich, Statistik fehlt | Letzte erfolgreiche Messung und Zeitpunkt der letzten Serverausgabe sichern. Bei gleicher Spielerzahl mit 1 Hz wiederholen und prüfen, ob Konsole und Bewegungsweiterleitung gleichzeitig stocken. Zeitlimit unverändert lassen. |
| Niedrige tatsächliche Senderate und hohe `driverLoopP99Ms` | CPU und Speicher des Node-Prozesses separat beobachten. Bleibt die Server-Tickzeit niedrig, zunächst die Last des Testtreibers reduzieren und die Zielrate erneut verifizieren. |
| Tickzeit steigt mit der Spielerzahl | Bewegungsrate halbieren und Lobby mit flacher Welt vergleichen. Bei 500 gegenseitig sichtbaren Spielern und 2 Hz entstehen theoretisch bis zu 499.000 Empfänger-Updates pro Sekunde vor Filterung und Bündelung. Sichtbarkeit, Paketaufbau und Schreibwarteschlangen getrennt messen. |
| TPS stabil, p99 der Weiterleitung steigt | Unbeantwortete Stichproben, Ausgangspuffer, Kompression und langsame Empfänger untersuchen. p99 mit der Zahl tatsächlich zugestellter Stichproben melden. |
| Speicher wächst über mehrere Runden | Nach Abmeldungen Profile, Chunks, Arena-Instanzen, offene Aufgaben und Verbindungen zählen. Das Working Set allein belegt kein Speicherleck. |

Vorgeschlagene Freigabeschwelle pro Stufe sind vollständige Logins, kein unerwarteter Disconnect, sauberer Shutdown, mindestens 19,8 mittlere TPS, unter 40 mittlere MSPT und mindestens 95 % der angeforderten Senderate. Zusätzlich die p95-Latenz der lokalen Weiterleitung unter 100 ms halten und Ausreißer dokumentieren. Die Mittelwerte können kurze Aussetzer verdecken. Eine Zeitüberschreitung beendet die Stufe. Die Zahl öffentlich zugelassener Spieler unterhalb der höchsten in realistischen Mischtests bestätigten Last begrenzen. Auch mit bestandener Lobby-Messung getrennt parallele Duelle, Zuschauer, Neuverbindungen, Speichern und authentifizierte Logins prüfen.

## 4. Kampfabgleich mit 1.7.10

Zwei echte Spieler mit gleichem Kit auf ebener Fläche einsetzen. Einen eigenen 1.7.10-Referenzserver mit passendem Client getrennt vom modernen Obsidian-Client betreiben. Bei beiden Durchgängen Waffe, Rüstung, Verzauberungen, Blickrichtung und Untergrund festhalten. Die moderne Kamera und Animation separat vom serverseitigen Schaden bewerten.

- Je Versuch zehn Wiederholungen pro Rolle durchführen. Für niedrige, mittlere und hohe gemessene RTT getrennte Gruppen bilden. Auf Obsidian `/obsidian combat debug` und `/obsidian hitbox debug` verwenden. Für die subjektive Bewertung beide Anzeigen wieder deaktivieren.
- Aus dem Stand, im Sprint und seitlich versetzt schlagen. Danach W-Tap, S-Tap, Blocken, kritischen Treffer im Fallen, gegenseitigen Treffer und eine zweite Attacke unmittelbar vor und nach Ende der Immunität vergleichen.
- Start- und Landeposition des Ziels, maximale Höhe, HP-Differenz, Trefferzeit, Distanz zur Box und Ping festhalten. Bei mehreren Treffern zählen, ob zusätzlicher Rückstoß auftrat. Den normalen Sprung von zwei und drei Blöcken Höhe sowie die Vier-Block-Kante separat prüfen.
- Pro Änderung nur einen Wert variieren. Zuerst horizontalen und vertikalen Grundrückstoß prüfen, danach Sprintbonus, Luftverhalten und Reibung. Nach jeder Änderung dieselben Versuche mit vertauschten Rollen wiederholen. Auf dem Testserver stellt `/obsidian reload` nach Abschluss der Duelle die gespeicherten Werte wieder her.

| Build | Versuch und Rolle | RTT in ms | Treffer / Versuche | HP-Verlust | Abstand in Blöcken | Höhe | Eindruck und Zeitstempel |
| --- | --- | ---: | --- | ---: | ---: | ---: | --- |
| Referenz | | | | | | | |
| Kandidat | | | | | | | |

Median und Spannweite je Rolle vergleichen. Abweichungen bei identischen Treffern, ungewollte Positionskorrekturen und reproduzierbare Unterschiede bei der Sprintzurücksetzung vor der Freigabe klären. Hinweise aus `/obsidian alerts` mit der gemessenen Latenz und den Aufzeichnungen abgleichen.

## 5. Freigabe und Rückkehr zum vorherigen Stand

Eine verantwortliche Person protokolliert die getestete Kapazität, offene Fehler, Sicherung und Rückkehrzeit. Bei Profilverlust, fremden Rechten, doppelter Wertung oder wiederholtem Stillstand neue Beitritte am Zugang unterbinden und Belege sichern. Laufende Partien nach Möglichkeit abschließen und den Server kontrolliert stoppen. Den letzten geprüften Stand samt passender Datenkopie in einem getrennten Ordner validieren. Erst nach erfolgreichem Login, Profilvergleich und Testduell den Zugang wieder öffnen.

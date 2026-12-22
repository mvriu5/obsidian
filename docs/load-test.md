# Lokaler Lasttest für Obsidian

`tools/load-test.mjs` startet die angegebene Server-EXE in einem frischen temporären Verzeichnis auf einem freien Port von `127.0.0.1`. Jeder Lauf nutzt seine eigene Welt, eigene Spielerdaten und eine eigene Konfiguration. Der Test verbindet lokale Java-Protokollclients über TCP und entfernt das Testverzeichnis nach dem Herunterfahren. Er benötigt Node.js 20 oder neuer und unter Windows die mitgelieferte Windows PowerShell. Ein Minecraft-Konto ist für diesen isolierten Offline-Test entbehrlich.

## Erster Durchlauf

Im Projektordner in PowerShell ausführen und den EXE-Pfad dem lokalen Build anpassen.

```powershell
$exe = '.\target\release\obsidian.exe'
node tools/load-test.mjs $exe --clients 10 --seconds 15
node tools/load-test.mjs $exe --clients 10 --seconds 15 --lobby
```

Der Prozess schreibt Fortschritt und Serverwerte nach stderr, ein JSON-Ergebnis nach stdout. Ein Exitcode ungleich null kennzeichnet unter anderem abgebrochene Verbindungen, fehlende Bewegungsmessungen oder einen fehlerhaften Shutdown. Mit Strg+C lässt sich der Lauf abbrechen. Die Aufräumphase kann einige Sekunden dauern.

| Option | Standard | Bedeutung |
|---|---:|---|
| Erster Positionsparameter | `obsidian.exe` | Serverdatei relativ zum aktuellen Ordner oder absolut |
| `--clients` | 10 | 2 bis 512 lokale Sitzungen |
| `--seconds` | 30 | 1 bis 86400 Sekunden Messzeit nach dem Verbindungsaufbau |
| `--hz` | 2 | 1 bis 20 Bewegungsupdates pro Client und Sekunde |
| `--stagger-ms` | 100 | 10 bis 10000 ms Mindestabstand der Login-Starts |
| `--lobby` | aus | Aktiviert Practice und prüft den Spawn in der Lobby |

Der nächste Login beginnt frühestens nach dem vorherigen Weltbeitritt. Bei 500 Clients kann allein der Aufbau mehrere Minuten dauern. Der Server meldet seine ersten TPS nach fünf Sekunden. Deshalb dauert der Vorlauf mindestens rund 5,2 Sekunden. Die Sichtweite ist auf drei Chunks und die Kompressionsschwelle auf 256 Bytes festgelegt.

## Reproduzierbare Benchmark-Reihe

`tools/benchmark.mjs` plant und prüft die Messungen offline. Diese Befehle starten keinen Server.

```powershell
node tools/benchmark.mjs --plan --suite all
node tools/benchmark.mjs --self-test
node tools/soak.mjs --self-test
node tools/regression.mjs --self-test
```

Erst `--run` startet eine Messung. Die folgenden Beispiele sind Alternativen. `matrix` ist die Voreinstellung. Sie umfasst 25, 50, 100, 250 und 500 Clients für jeweils drei Minuten. `soak` misst 100 Clients über drei Stunden. `all` kombiniert beides. Für eine einzelne Stufe unterstützt `matrix` die Option `--clients`.

```powershell
node tools/benchmark.mjs --run .\target\release\obsidian.exe --clients 25
node tools/benchmark.mjs --run .\target\release\obsidian.exe --suite matrix
node tools/benchmark.mjs --run .\target\release\obsidian.exe --suite soak
```

Jede Stufe startet einen eigenen Server in einer neuen temporären Welt. Alle Clients befinden sich im selben Sichtbereich, mit reproduzierbaren UUIDs, zwei Rotationen pro Sekunde, Sichtweite 3 und Kompressionsschwelle 256. Die Clients verbinden sich nacheinander mit jeweils 120 ms Pause nach dem Login. Nach dem letzten Login folgen 6,5 Sekunden Aufwärmzeit. Die Reihe läuft seriell und bricht bei Fehlern ab. Bei 500 Clients kann allein die Verteilung der Bewegungen bereits den Testtreiber überlasten. Verwende einen geeigneten Testrechner und behalte die Systemauslastung im Blick.

Jeder Aufruf erzeugt ein neues Verzeichnis `benchmark-*`. Darin enthält `plan.json` Angaben zur Hardware, zu Node.js und den SHA-256-Prüfsummen von Server und Treiber. Zu jeder Stufe gehören rohe Messpunkte in `soak-*.jsonl` und bei erfolgreicher Auswertung eine Zusammenfassung in `<Clients>-<Minuten>.json`. `summary.json` protokolliert abgeschlossene Stufen und den Gesamtstatus. Nur `done: true` bestätigt den vollständigen Durchlauf. Vorherige Ergebnisse bleiben erhalten. Strg+C fordert einen kontrollierten Stopp an.

* **Latenz** misst je Client den Weg eines Drehsignals bis zum nächsten Beobachter im Ring über die tatsächlich übertragenen Entity- und Winkelwerte. Die kumulativen Perzentile haben 0,1 ms Auflösung bis 6.000 ms. Der Treiber behält höchstens 256 ausstehende Messungen pro Sender.
* **CPU und RAM** beziehen sich auf den Serverprozess. CPU ist auf alle logischen Kerne normiert. Die Tabellen zeigen Stichprobenmittel und beobachtete Spitzen. `ramDeltaMiB` ist die Änderung vom ersten bis zum letzten Messpunkt.
* **Netzwerk** zählt die Summe der über alle Client-Sockets gelesenen und geschriebenen Bytes nach dem Aufwärmen. `wireMiBps` enthält das Spielprotokoll einschließlich Kompression, ohne TCP-Header und ohne Dashboard.
* **Tickdauer** zeigt mittlere MSPT sowie den größten beobachteten Tick und das höchste P95 der erfassten Profilerfenster. Messpunkte liegen rund zehn Sekunden auseinander. Dazwischen können Spitzen fehlen.
* **Messqualität** gilt bei über 5 % Abweichung von der gewünschten Senderate, einem P99 der Node-Ereignisschleife über 100 ms oder weniger als 95 % zugeordneten Antworten als unzureichend. Die Reihe stoppt und markiert die Ursache. Diese Grenzen sind Kriterien für den Testaufbau und keine Kapazitätszusage.

### Vergleich mit Paper

Für einen Vergleich liest das Werkzeug extern erhobene Paper-Daten im selben JSONL-Format. Es startet keine Java-Instanz und setzt keine EULA-Option. Nutze dieselbe Maschine, Weltgeometrie, Sichtbarkeit, Aufwärmzeit, Last und dieselben Messfenster. Dokumentiere Java-Version, Heap, Plugins und Startparameter separat. Der Import prüft das Dateiformat und die Szenarioparameter. Die Gleichwertigkeit des externen Testaufbaus muss bei der Messung sichergestellt werden.

```powershell
node tools/benchmark.mjs --summarize .\obsidian.jsonl
node tools/benchmark.mjs --compare .\obsidian.jsonl .\paper.jsonl
```

Die erste Zeile des Paper-Berichts enthält dieselben Konfigurationsfelder wie der Obsidian-Bericht, ergänzt um `"implementation":"Paper"` und `"build"` mit der tatsächlichen Versionskennung. Der Vergleich erwartet `scenario: "rotation-v2"`, Protokoll 779, `lobby: false`, `viewDistance: 3`, `compression: 256`, `hz: 2` sowie identische `minutes` und `clients`. Jede folgende Messzeile enthält:

* `seconds` ab Messbeginn, `players`, `tps`, `mspt`, `cpu` in Prozent, `ram` in MiB, `tick.p95` und `tick.peak` in ms.
* Kumulative Zähler `sent`, `received`, `bytes`, `corrections`, `disconnects`, `latencyMs.matched`, kumulative Perzentile `latencyMs.p50`, `latencyMs.p95`, `latencyMs.p99` und `driverLoopP99Ms`.

Die letzte Zeile enthält `done: true`, `samples` mit der Anzahl der Messzeilen und `disconnects: 0`. Fehlende Daten und gescheiterte Messungen verhindern einen Vergleich. Für Vergleiche zwischen Obsidian-Versionen gibt es zusätzlich den [Regressionstest](profiler.md#version-regression-gate).

## Kampflast mit allen Kits

`tools/combat-benchmark.mjs` lässt 25 oder 50 Testspieler in echten Duellen gegeneinander kämpfen. Die Paare wechseln durch alle 14 Kits, mit unterschiedlicher Spielstärke und verschiedenen Kampfstilen. Geprüft werden Paarung, Ergebnis, Rückkehr in die Lobby und Inventar. Bei `builduhc`, `bridge`, `bedfight` und `fireballfight` setzt ein Spieler zusätzlich einen Block, damit eine wiederverwendete Arena auf vollständiges Zurücksetzen geprüft wird.

```powershell
node tools/combat-benchmark.mjs --self-test
node tools/combat-benchmark.mjs --run .\target\release\obsidian.exe --clients 50 --minutes 3
node tools/combat-benchmark.mjs --run .\target\release\obsidian.exe --clients 50 --minutes 3 --ping 150 --jitter 60 --loss 8
node tools/combat-benchmark.mjs --check .\benchmark-combat-<Zeit>.jsonl
```

`--kit` beschränkt den Lauf auf ein Kit, `--skill` auf eine Spielstärke, `--seed` macht die Zufallswerte der Spieler wiederholbar. `--ping -1` verteilt verschiedene Latenzen. Der Test belegt die Ports 25566, 8767 und 8765, deshalb darf nur ein Lauf gleichzeitig aktiv sein und das Lab muss beendet sein. Bei ungerader Spielerzahl bleibt ein Spieler in der Lobby.

Exitcode 1 bedeutet weniger als 19,5 TPS, mehr als 25 MSPT, zu wenig Kampf, verlorene Dashboard-Abfragen oder einen überlasteten Testtreiber. Anti-Cheat-Meldungen stehen im Ergebnis. Da die Testspieler regulär spielen, ist jede davon ein möglicher Fehlalarm. Duelle, die das Zeitlimit abschneidet, zählen als Aufgabe. `corrections` zählt Positionskorrekturen des Servers während der Kämpfe je Kit. Die Testspieler kennen Arenawände und feste Hindernisse nicht und laufen dagegen, deshalb taugt der Wert nur zum Vergleich gleicher Läufe und nicht als Maß für Desync bei echten Clients.

## Mehrstündiger Dauertest

`node tools/soak.mjs --self-test` prüft die Messwertauswahl, Eingabegrenzen und Bewegungsdaten offline. Erst `--run` startet einen eigenen Server und lokale Clients. Ein Beispiel für zwei Stunden in der Lobby ist

```powershell
node tools/soak.mjs --run .\target\release\obsidian.exe --minutes 120 --clients 10 --hz 2 --lobby
```

Der Test erlaubt 1 bis 1.440 Minuten, 2 bis 500 Clients und 1 bis 10 Drehungen je Sekunde. Ohne `--lobby` startet er in der normalen Welt. Anlauf, Login und Aufräumen kommen zur Messzeit hinzu. Spiel und Dashboard verwenden eigene Ports auf 127.0.0.1. Die temporäre Testwelt wird nach dem Stopp entfernt. Der Prozess übernimmt keine OBSIDIAN-Umgebungsvariablen.

Die Datei `soak-<Zeit>-<PID>.jsonl` im Arbeitsordner enthält die Konfiguration, etwa alle zehn Sekunden einen Messpunkt und zum Schluss den Status. `lines` und `warnings` zählen Konsolenzeilen und Zeilen mit Warnungs- oder Fehlerbegriffen kumulativ. Auch die Bewegungszähler sind kumulativ. Bedeutung der übrigen Werte siehe [Profiler](profiler.md). CPU ist hier auf die verfügbaren logischen Kerne normiert. Eine Speicherwarnung allein beendet den Lauf nicht.

Der Test meldet einen Fehler bei getrennten Clients, ausbleibenden Bewegungen, veralteten Messdaten und Zeitüberschreitungen. Die Grenzen betragen 30 Sekunden für den Start, 10 Sekunden je Login, 5 Sekunden je Dashboard-Abfrage und 15 Sekunden für das Herunterfahren. Strg+C bricht den Test kontrolliert ab. Fehlt der abschließende Datensatz mit `done: true`, gilt der Lauf als unvollständig.

## Stufenweise messen

Größere Stufen nur auf einem geeigneten Testrechner ausführen. Die Anzahl zugestellter Bewegungen wächst in einer gemeinsamen Welt annähernd quadratisch. Vor jeder Erhöhung die Werte des vorherigen Laufs prüfen. Die folgende PowerShell-Funktion nimmt die gewünschte Stufe explizit entgegen und schreibt pro Lauf eine eigene Datei.

```powershell
function Measure-ObsidianLoad {
    param([ValidateSet(10,50,100,250,500)][int]$Clients = 10, [int]$Seconds = 120)
    $stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
    $report = "load-$Clients-$stamp.json"
    node tools/load-test.mjs $exe --clients $Clients --seconds $Seconds --hz 2 --stagger-ms 100 |
        Set-Content -Encoding utf8 -Path $report
    if ($LASTEXITCODE -ne 0) { throw "Lasttest fehlgeschlagen. Siehe $report" }
    Get-Content -Raw -Path $report | ConvertFrom-Json |
        Select-Object clients,actualHz,meanTps,meanMspt,latencyMs,disconnects,cpuPercentOneCore,workingSetMiB
}
Measure-ObsidianLoad -Clients 10
```

Für einen einstündigen Dauertest bei gleicher Last `Measure-ObsidianLoad -Clients 10 -Seconds 3600` verwenden. Für Vergleiche denselben Release-Build, dieselbe Hardware und dieselben Parameter wählen. Mindestens drei Wiederholungen pro Stufe helfen, Ausreißer einzuordnen. Die verfügbaren Laststufen sind keine Zusage über die erreichbare Spielerzahl.

## Messwerte lesen

* **Erreichte Last** – `joined`, `rampMs`, `sent`, `actualHz` und `stalls` zeigen, ob die geplante Last zustande kam. Die Clients bewegen sich um wenige Zentimeter um den Spawn und ändern ihre Blickrichtung. Der Treiber verteilt die Sendetermine und überspringt verpasste Termine. Bei mehr als 64 KiB ausstehenden Schreibdaten überspringt er das Update und zählt einen Stau.
* **Weiterleitung** – `received` zählt zugestellte relative Bewegungs- und Rotationspakete aller Clients. `latencyMs` misst pro Sender die Zeit vom Absenden bis zum passenden Paket beim jeweils nächsten Client im Ring. Entity-ID und kodierte Blickwinkel ordnen die Messpunkte zu. Das umfasst TCP, Server und Node-Ereignisschleife. Die Messung enthält weder Rendering noch Internetlaufzeiten.
* **Verteilung** – `p50`, `p95` und `p99` beruhen auf einem Histogramm mit 0,1 ms Auflösung bis 6000 ms. Größere Latenzen landen in der letzten Klasse. `max` zeigt den höchsten beobachteten Einzelwert. Pro Sender bleiben bis zu 256 ausstehende Messungen im Speicher. `unmatched` zählt nach 250 ms Nachlauf unbestätigte Updates. Auch Korrekturen und verspätete Verarbeitung können diesen Wert erhöhen.
* **Server** – `stats` enthält die Konsolenwerte ungefähr alle fünf Sekunden und am Ende. `meanTps` und `meanMspt` mitteln die Stichproben. TPS und MSPT beziehen sich jeweils auf das letzte abgeschlossene Serverfenster. Kurze Tests können daher noch Aufbauzeit enthalten. `disconnects`, `failures` und `corrections` auf Auffälligkeiten prüfen.
* **Ressourcen** – `cpuPercentOneCore` misst die CPU-Zeit des Serverprozesses zwischen erster und letzter Messung. 100 Prozent entsprechen einem voll belegten logischen Kern. `workingSetMiB` zeigt Anfang, Ende und höchsten gemessenen Arbeitsspeicherwert. Kurze Spitzen zwischen Messpunkten können fehlen. Die Clients laufen im separaten Node-Prozess auf derselben Maschine. Ein hoher Wert für `driverLoopP99Ms` oder zu niedriges `actualHz` kann auf Überlastung des Testtreibers hinweisen.

Das Szenario misst viele Spieler im selben Sichtbereich. Kämpfe, Weltwechsel, Erkundung neuer Chunks und die Mojang-Anmeldung sind eigene Lastprofile.

## Lokaler Kurztest während der Entwicklung von 0.16

Windows, Debug-Build, 16 logische Kerne, Lobby, Sichtweite 3 und zwei Drehungen pro Sekunde. Nach dem sukzessiven Login lief jede Messung sechs Sekunden. Andere Tests liefen zeitweise auf demselben Rechner. Die Stichproben liegen vor der letzten Optimierung der Tab-Liste.

| Clients | TPS | MSPT | Weiterleitung p95 |
| ---: | ---: | ---: | ---: |
| 50 | 20,16 | 2,81 | 1,8 ms |
| 100 | 19,98 | 5,54 | 3,8 ms |
| 250 | 19,39 | 34,45 | 157,3 ms |
| 500 | – | – | – |

Alle 500 Logins gelangen. Die Konsolenstatistik kam beim größten Durchlauf nicht innerhalb des Testzeitlimits an. Dieser Durchlauf ist fehlgeschlagen. Für die Kapazitätsplanung längere Messungen im Release-Build mit realistischen Bewegungsraten und parallelen Duellen durchführen.

Im Dashboard unter Spieler → Testspieler → Netzwerksimulation kannst du pro Client Jitter bis ±100 ms und bis zu 20 Prozent simulierten Verlust einstellen. Ein Verlust verzögert die Zustellung um mindestens 100 ms. Die FIFO-Reihenfolge bleibt erhalten. Das modelliert die Wartezeit einer erneuten TCP-Übertragung, keine physische Paketaufzeichnung.

# Obsidian Practice Lab

Ein lokaler Testdienst mit integrierter Dashboard-Steuerung für Obsidian 0.30 und Java 26.4.1 (Protokoll 779). Es verwendet die normalen Netzwerkpakete und Practice-Befehle. Du brauchst keinen zweiten Account. Das Lab startet eine eigene Testinstanz und verbindet erst auf deine Anweisung virtuelle Spieler.

## Dashboard

**Spieler → Testspieler** verwaltet die virtuellen Clients. Die Testumgebung läuft separat. **Matches** zeigt Duelle des jeweils geöffneten Servers mit Karte und 3D-Kamera.

Unter **Replays → Aufnehmen** werden Beobachtungen der virtuellen Clients aufgezeichnet. Die Aufnahme läuft beim Wechsel der Dashboard-Ansicht im selben Tab weiter. Lass ihn sichtbar. Unter **Aufnahme beenden** kannst du den Clip abspielen, die Arena und Geschwindigkeit wechseln, einzelne Bilder untersuchen und die Kamera bewegen. Währenddessen läuft der Server weiter. Die Wiedergabe sendet keine Spielbefehle.

Die Obergrenze beträgt 2400 Bilder oder 24 MiB. Exportiere den Clip vor dem Neuladen oder Schließen. Der JSON-Export enthält Spielernamen, Messwerte und Ereignisse. **Importieren** unterstützt auch vorhandene Clips im Format obsidian-lab-1.

## Einen Gegner hinzufügen

Über **Test starten** im Kopfbereich planst du eine Serie. Der Fortschritt bleibt beim Seitenwechsel sichtbar. Über **Matches → Match auswählen → 3D-Kamera** kannst du ein Duell verfolgen.

1. Im Projektordner **Start-Lab.cmd** öffnen. Dafür brauchst du Node.js 22 oder neuer und die mitgelieferte `obsidian-0.30.exe`. Der Starter öffnet das [Dashboard](http://127.0.0.1:8767) und eine leere lokale Testinstanz. Falls sich der Browser nicht öffnet, die Adresse manuell aufrufen.
2. In Minecraft Java über **Direktverbindung** mit `127.0.0.1:25566` verbinden. Der normale Server auf Port 25565 wird nicht verwendet.
3. Im Dashboard unter **Spieler → Testspieler** den Spieler **LabNova** hinzufügen, **Kämpfen** und die automatische Annahme auswählen.
4. Im Spiel `/obsidian duel LabNova classic` eingeben. Alternativ im Dashboard **Unranked beitreten** auswählen und selbst mit `/obsidian queue classic` derselben Warteschlange beitreten.
5. Mit **Aufgeben** eine laufende Partie aufgeben. **Verbindung trennen** schließt die Verbindung. Mit **Strg+C** in der Lab-Konsole den Testserver und das Dashboard beenden. Das Schließen des Browser-Tabs allein beendet die Prozesse nicht.

Der Gegner kann stehen bleiben, sich nähern oder kämpfen. Er reagiert auf Treffer und nutzt je nach Kit Heiltränke, Suppe, Äpfel, Bogen oder Perlen. Die Bewegung orientiert sich an der ebenen Kampffläche auf Höhe 65 oder am Dohyo-Ring auf Höhe 71. Der virtuelle Gegner beherrscht keine komplexe Wegfindung. Für manuelle Teamkämpfe einen Gegner als Ziel eintragen. Im automatischen 2v2 übernimmt das Werkzeug die Zielzuordnung.

Über das Dashboard kannst du Duelle und Partys verwalten, zuschauen oder einen Rückkampf anfordern. Bei aktivierter automatischer Annahme werden sowohl Duell- als auch Party-Einladungen angenommen. Im Feld für Practice-Befehle reichen zum Beispiel `vote Highlands`, `party split classic`, `party leave`, `profile` und `history`. Das Lab erlaubt nur die in rules.mjs freigegebenen Practice-Befehle.

### Kits und Warteschlange

Die 14 Kits stehen für direkte Duelle und Warteschlangen zur Verfügung. Benutze im Spiel zum Beispiel `/obsidian duel LabNova boxing`. Im Dashboard ergänzt **Practice-Befehl** das Präfix `/obsidian` selbst.

| Eingabe im Dashboard | Wirkung |
| --- | --- |
| `queue sumo` | Unranked auf Dohyo beitreten |
| `ranked archer` | In die gewertete Archer-Warteschlange einreihen |
| `queue status` | Aktuellen Stand abfragen |
| `queue ping 100` | Ping-Grenze beim Matchmaking einstellen |
| `queue region any` | Regionseinschränkung aufheben |
| `vote Dohyo` | Kartenstimme abgeben |
| `top boxing` | Rangliste für Boxing abfragen |

**Simulierter Ping** lässt sich beim Hinzufügen, in den Verhaltenseinstellungen und für eine Testserie setzen. Wähle Aus, 10, 30, 60, 100 oder 150 ms. **Gemischt** verteilt die fünf Verzögerungen reihum. Nach der Anmeldung verzögert der virtuelle Client eingehende und ausgehende Daten jeweils um die Hälfte des Werts. Der eigene Java-Client bleibt davon unberührt. Die tatsächliche Laufzeit kann durch Serverlast und lokale Verarbeitung höher ausfallen. Paketverlust und wechselnde Netzqualität werden nicht simuliert. Der Befehl `queue ping` ändert nur den Suchfilter.

## Automatische Serien

Vor dem Start alle manuellen Testspieler trennen und selbst die Testinstanz verlassen. Bis zum Ende der Serie nicht erneut verbinden. Die Schaltfläche **Testserie starten** startet die gewählte Serie. Es gibt keinen automatischen Start beim Öffnen, Aktualisieren oder Neustarten. Zwei bis 50 virtuelle Spieler, maximal 100 Runden pro Gruppe. Bei einem Fehler endet die Serie mit einer Meldung im Protokoll. Stoppen trennt alle Spieler der Serie.

| Szenario | Geprüfter Ablauf |
| --- | --- |
| Kit-Rotation | Unranked ab dem ausgewählten Kit, anschließend zyklischer Wechsel. Für alle 14 Kits mindestens 14 Runden wählen. |
| Ranked | Getrennte Queue, Sieg und Niederlage, symmetrische Elo-Änderung und Abgleich mit dem Profil. |
| Verbindungsabbruch | Ein Gegner trennt sich nach dem Countdown. Der andere erhält den Sieg. Der getrennte Spieler meldet sich mit derselben Identität erneut an. |
| Party · 2v2 | Einladungen und Beitritt, Teams aus jeweils zwei Spielern, gemeinsame Wertung. Spielerzahl durch vier teilbar. |
| BuildUHC | Ein Spieler platziert einen Block, prüft den Verbrauch und gibt auf. Ab zwei Runden prüft das erneute Platzieren an derselben Stelle auch die Wiederverwendung des Bauplatzes. |

Die Rotation folgt dieser Reihenfolge ab dem gewählten Startkit und beginnt danach wieder vorne.

1. `classic`, `nodebuff`, `combo`, `builduhc`
2. `boxing`, `sumo`, `soup`, `gapple`
3. `bedfight`, `fireballfight`, `pearlfight`, `archer`, `bridge`, `stickfight`

Das Lab prüft die sichtbaren Gegner, die Startausrüstung stichprobenartig, die Rückkehr zur Lobby sowie Leben und Inventar. Bei Sumo und StickFight prüft es auch Karte und Starthöhe. Eine erfolgreiche Serie belegt nicht, dass jede einzelne Spielregel oder jeder natürliche Siegweg des Kits funktioniert.

Bei Rotation, Ranked und 2v2 erzwingt das Lab nach 30 Sekunden ohne Entscheidung eine Aufgabe. Für Gapple, Boxing, Soup, Bridge, BedFight und FireballFight sind es 90 Sekunden. Solche Aufgaben werden protokolliert. Siege und Niederlagen zählen die beteiligten Spieler. Die Anzeige für TPS, MSPT, Spielerzahl und unter Windows den Arbeitsspeicher der Serverinstanz aktualisiert sich etwa alle fünf Sekunden. Diese lokalen Testläufe ersetzen keine Latenztests mit echten Spielern.

### Spielstärke und Kampfstil

Die Spielstärke einer Serie bestimmt Klicktempo, Reaktionszeit, Zielfehler, Reichweite und den Zeitpunkt der Heilung. Zur Wahl stehen `steady` (bisheriges Verhalten), `beginner`, `average`, `expert` und `mixed`. Bei `mixed` wechseln die drei Stufen reihum. Zusätzlich gibt es die Stile `rush`, `strafe`, `reset` (Sprint-Reset per W-Tap) und `defensive` (Blockhit und Rückzug). Die Werte sind für Lasttests gewählt und nicht aus Aufnahmen echter Spieler kalibriert.

### Messwerte und Fehlerberichte

**Performance** zeigt Servermesswerte. Unter **Replays → Diagnosen** stehen die letzten Ereignisse sowie bis zu zehn exportierbare Fehlerberichte. Sichere Berichte vor dem Beenden der Testumgebung.

## Trennung und Betrieb

Jeder Start nutzt einen neuen Ordner unter `%TEMP%\obsidian-lab-…`. Dort liegen Konfiguration, Welt, SQLite und Sicherungen dieser Sitzung. Die Konsole zeigt den Pfad an. Die Sitzung bleibt nach dem Beenden zur Untersuchung erhalten. Das Lab kopiert keine Spielerprofile oder Zugangsdaten. Alle drei Dienste verwenden IPv4-Loopback. Das Test-Dashboard läuft auf Port 8767, die Node.js-Schnittstelle auf 8765 und die Minecraft-Testinstanz auf 25566. Das normale Dashboard auf Port 8766 verwaltet den Hauptserver auf 25565. Keine Ports weiterleiten. Bei belegten Ports bricht der Start ab. Das Tool benötigt keine npm-Pakete.

Alternativ aus dem Projektordner ohne automatisches Öffnen des Browsers starten mit `node tools/lab/main.mjs --launch`. Nur die folgenden Offline-Prüfungen arbeiten ohne Server und ohne Spielverbindungen.

```powershell
node --test (Get-ChildItem tools/lab/*.test.mjs).FullName
```

## Kartendaten neu erzeugen

Die gerenderten Ansichten sind enthalten. Nach Änderungen an den Layouts im Projektordner unter PowerShell 7.4+ ausführen. Dafür werden Rust und Node.js 22.2 oder neuer benötigt.

```powershell
cargo build -p obsidian-practice
rustc --edition 2024 tools/lab/export-layouts.rs --extern obsidian_practice=target/debug/libobsidian_practice.rlib -o "$env:TEMP/obsidian-atlas.exe"
& "$env:TEMP/obsidian-atlas.exe" > "$env:TEMP/obsidian-layouts.txt"
node tools/lab/render-maps.mjs "$env:TEMP/obsidian-layouts.txt"
```

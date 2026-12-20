# Obsidian-Plugins

Kopiere `plugins/welcome.wat.example` nach `plugins/welcome.wat` und lade die Plugins neu. Mit `/obsidian welcome Hallo` erhältst du eine persönliche Nachricht. `/obsidian staffdemo` erscheint nur für Administratoren. Die Datei `welcome.wat.toml` kann mit `delay = 40` die Begrüßung auf zwei Sekunden nach dem Beitritt verschieben. Der Zähler `uses` in `welcome.wat.data.json` zählt die Aufrufe von `welcome`.

Die Laufzeit lädt reguläre Dateien mit Endung `.wat` oder `.wasm` in alphabetischer Reihenfolge. Eine Datei mit Endung `.example` bleibt inaktiv. Ein Neuladen erzeugt neue Instanzen und verwirft die Timer und globalen Variablen der alten Instanzen.

## Ereignisse

Jedes Modul exportiert `obsidian_event(kind, actor, target, value) -> i32`. Alle Parameter haben den Typ `i32`. Die Spieler-ID in `actor` gilt für eine Verbindung. Nutze sie nur während der Sitzung. Die Laufzeit verknüpft Rückgabewerte bitweise mit ODER. Ein Veto hat Vorrang. Mit 0 bleibt der Standardablauf unverändert.

| kind | Ereignis | Zusätzliche Daten | Rückgabewerte |
|---|---|---|---|
| 1 | Beitritt | value = bisherige Spielerzahl | 1 ablehnen, 2 Schwert geben |
| 2 | Verlassen | | 16 Punktestände löschen, 32 verbleibende Spieler zurücksetzen |
| 3 | Angriff | target = Ziel, value = Schaden × 100 | 1 abbrechen |
| 4 | Tödlicher Treffer | actor = Angreifer, target = Opfer | 4 alle zurücksetzen, 8 Punkt vergeben |
| 5 | Tick | value = Ticknummer | 0 |
| 6 | Block abbauen | target = Blockitem oder 0, value = gehaltenes Item | 1 abbrechen |
| 7 | Block platzieren | target = Item, value = Paket-ID | 1 abbrechen |
| 8 | Interaktion | target = Item, value = Paket-ID | 1 abbrechen |
| 9 | Inventar | target = Paket-ID, value = Slot, Aktion oder 0 | 1 abbrechen |
| 10 | Eigener Befehl | target = Token, value = Adminstatus | 0 |
| 11 | Timer | target = Token des Timers | 0 |
| 12 | Bewegung | | 1 abbrechen |
| 13 | Respawn | | 0 |
| 14 | Chat | Text über args, value = UTF-8-Länge | 1 abbrechen |
| 15 | Projektiltreffer | | 1 abbrechen |
| 16 | Tod | | 0 |
| 17 | GUI-Klick | | 1 abbrechen |
| 18 | Practice-Duell beginnt | actor = Teilnehmer, target = Arena-Index, value = Kit-Index | 0 |
| 19 | Practice-Duell endet | actor = Teilnehmer, target = Gewinner-ID oder 0 ohne Sieger, value = 1 für Ranked und 0 für Unranked | 0 |
| 20 | Zuschauer tritt bei | actor = Zuschauer, target = beobachteter Spieler, value = Arena-Index | 0 |
| 21 | Instanz bereit | actor = Spieler, target = 0, value = 1 bei Void-Terrain, sonst 0 | 0 |
| 22 | Linksklick auf die persönliche Figur | actor = Spieler, target = ID der Figur, value = 0 | 0 |

Die Ereignisse 18 bis 22 sind Benachrichtigungen. Das Modul erhält 18 und 19 pro Teilnehmer. Ein Sieg liegt vor, wenn bei 19 die Gewinner-ID mit `actor` übereinstimmt. Die Arena-Indizes 0 bis 6 stehen für Citadel, Oasis, Glacier, Highlands, Zenith, Ember und Dohyo. Dohyo ist für Sumo reserviert. Während 18 bis 20 akzeptiert `ui` nur die Anzeigearten 1 bis 5 sowie 10 und 11 für den jeweiligen `actor`. Rückgabeflags ändern weder Matchablauf noch Ergebnis.

| Index | Kit | Index | Kit |
|---|---|---|---|
| 0 | `classic` | 7 | `gapple` |
| 1 | `nodebuff` | 8 | `bedfight` |
| 2 | `combo` | 9 | `fireballfight` |
| 3 | `builduhc` | 10 | `pearlfight` |
| 4 | `boxing` | 11 | `archer` |
| 5 | `sumo` | 12 | `bridge` |
| 6 | `soup` | 13 | `stickfight` |

Ereignis 21 folgt, sobald eine Verbindung bereit ist, die Instanz wechselt oder die Plugins neu geladen wurden. Instanzname und Spielerzahl beziehen sich auf die letzte Momentaufnahme des Serverticks. Während Ereignis 1 ist der neue Spieler noch nicht darin enthalten. Ereignis 22 setzt eine sichtbare Figur, freie Sichtlinie und höchstens 3,5 Blöcke Abstand voraus.

## Importe aus dem Modul obsidian

Alle Funktionsargumente und Rückgaben sind `i32`. Textfunktionen verwenden den exportierten linearen Speicher `memory`. Zeiger und Längen beziehen sich auf UTF-8-Bytes ohne Nullterminierung.

| Funktion | Verhalten |
|---|---|
| `register(ptr,len,token,admin)` | Nur während der WASM-Startfunktion. Registriert einen Unterbefehl von `/obsidian`. admin ≠ 0 erfordert Adminrechte. 1 bei Erfolg, sonst 0. |
| `is_admin()` | 1 bei einem Administrator während des eigenen Befehls, sonst 0. |
| `has_permission(ptr,len)` | Liest die Regel `perm_<name>` aus der TOML-Datei des Moduls. Der Name hat 1 bis 27 Zeichen aus `a-z`, `0-9` und `_`. Wert 1 erlaubt Operatoren, 2 alle Spieler. Andere oder fehlende Werte verweigern den Zugriff. Liefert 1 bei Erlaubnis. Das Modul prüft das Ergebnis selbst. |
| `world_name(ptr,capacity)` | Schreibt den Namen der Instanz von `actor` und liefert die Bytezahl. Bei fehlender Instanz, zu kleinem Puffer oder Speicherfehler kommt −1 zurück. |
| `world_population()` | Anzahl nicht versteckter Spieler in der Instanz von `actor`, sonst −1 bei fehlender Instanz. |
| `practice_name(category,index,ptr,capacity)` | Kopiert den Arena-Namen (Kategorie 0) oder Kit-Namen (Kategorie 1) als UTF-8. Liefert die Bytezahl oder −1 bei ungültiger Kategorie, ungültigem Index, unzureichendem Platz oder Speicherfehler. |
| `args(ptr,capacity)` | Kopiert Befehlsargumente ohne Befehlsnamen oder den Chattext. Gibt die Bytezahl zurück, bei Platzmangel oder Fehler −1. |
| `after(delay,token)` | Einmaliger Timer für denselben actor nach 1 bis 72.000 Ticks. 1 bei Erfolg. Beim Verlassen verfallen die Timer des Spielers. |
| `every(period,token)` | Wiederholt Ereignis 11 im Abstand von 1 bis 72.000 Ticks. Der erste Aufruf erfolgt nach einem Intervall. Liefert 1 bei Erfolg, sonst 0, etwa bei schon belegtem Token desselben Spielers. |
| `cancel_timer(token)` | Entfernt alle Timer des aktuellen Spielers mit diesem Token und liefert ihre Anzahl. Auch im Timer selbst verwendbar. Timer bleiben bei Instanzwechsel aktiv und werden bei Verbindungsende automatisch entfernt. |
| `config(ptr,len,fallback)` | Liest eine Ganzzahl aus der optionalen Datei `<Modulname>.toml`. |
| `get(ptr,len,fallback)` | Liest eine gespeicherte Ganzzahl aus dem eigenen Datenbestand. |
| `put(ptr,len,value)` | Setzt eine Ganzzahl. 1 bei Erfolg. Die Laufzeit speichert Änderungen alle 100 Tick-Ereignisse in `<Modulname>.data.json`. |
| `ui(kind,ptr,len)` | Stellt einen Effekt für actor in die Warteschlange. 1 bestätigt die Aufnahme. Der Server prüft den Inhalt beim Anwenden. |

Die IDs für `ui` sind 1 für Chat, 2 für Aktionsleiste, 3 für Titel, 4 für Seitenleiste und 5 für Bossleiste. 6 öffnet eine GUI mit `Titel|item|item`, 7 vergibt `item|Name`, 8 vergibt Erfahrungspunkte als Dezimalzahl. 9 zeigt eine statische Figur mit `Name|x|y|z`. Ein leerer Text bei 9 entfernt sie.

Art 10 setzt die persönliche Tab-Anzeige mit `Kopfzeile|Fußzeile`. Art 11 zeigt ein zum Betrachter ausgerichtetes Hologramm mit `Text|x|y|z`. Ein leerer Text entfernt jeweils die Anzeige. Jeder Spieler sieht höchstens eine Plugin-Figur und ein Plugin-Hologramm. Mehrere Module teilen sich diese Plätze. Die Koordinaten müssen innerhalb der aktuellen Welt liegen.

## Persönliche Anzeige mit Timer

Kopiere [guide.wat.example](guide.wat.example) nach `plugins/guide.wat` und setze in `plugins/guide.wat.toml` die Zeile `perm_guide = 1`. Lade die Plugins neu. Auf flachem Terrain sehen Operatoren bei X 2, Y 64, Z 2 eine Figur mit einem Hologramm. Ein Timer zeigt einmal pro Sekunde die aktuelle Instanz in der Aktionsleiste. Ein Linksklick auf die Figur stoppt den Timer und zeigt einen Hinweis in der Tab-Liste. Passe die Positionen an die Welt an. Das Beispiel bleibt standardmäßig inaktiv.

## Arena beim Zuschauen einblenden

Speichere das Beispiel als `plugins/watch.wat`. Beim Beitritt als Zuschauer zeigt es den Namen der Arena in der Aktionsleiste.

```wat
(module
  (import "obsidian" "practice_name" (func $name (param i32 i32 i32 i32) (result i32)))
  (import "obsidian" "ui" (func $ui (param i32 i32 i32) (result i32)))
  (memory (export "memory") 1)
  (func (export "obsidian_event")
    (param $kind i32) (param $actor i32) (param $target i32) (param $value i32)
    (result i32) (local $len i32)
    (if (i32.eq (local.get $kind) (i32.const 20))
      (then
        (local.set $len (call $name (i32.const 0) (local.get $value) (i32.const 0) (i32.const 160)))
        (if (i32.gt_s (local.get $len) (i32.const 0))
          (then (drop (call $ui (i32.const 2) (i32.const 0) (local.get $len)))))))
    i32.const 0))
```

## Grenzen

Die Laufzeit stellt weder WASI noch direkten Zugriff auf Dateien oder Netzwerk bereit. Installiere nur vertrauenswürdige Module, da sie das Spielgeschehen beeinflussen können. Bei einer WASM-Falle deaktiviert der Server das Modul bis zum nächsten Laden. Damit entfallen auch seine Vetos.

- Höchstens 16 Module zu je 512 KiB, ein linearer Speicher mit 2 MiB und eine Tabelle mit 1024 Elementen pro Modul.
- 50.000 Ausführungseinheiten pro Aufruf, maximal 32 Aufrufe der Text- und Timerfunktionen pro Ereignis. Ein Modul kann 16 Effekte mit je 160 Bytes puffern.
- Pro Modul höchstens 32 aktive Timer und vier fällige Ausführungen pro Tick. Weitere fällige Timer warten bis zum nächsten Tick.
- Acht Befehle pro Modul, 256 Bytes Befehlsargumente und 1024 Bytes Chattext. Doppelte Befehle zwischen Modulen verhindern das Laden.
- Schlüssel und Befehlsnamen verwenden 1 bis 32 Zeichen aus `a-z`, `0-9` und `_`. Konfiguration und Daten enthalten jeweils bis zu 64 Einträge in einer flachen Zuordnung von Schlüsseln zu Ganzzahlen und höchstens 8 KiB pro Datei.

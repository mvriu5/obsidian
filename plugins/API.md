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

## Importe aus dem Modul obsidian

Alle Funktionsargumente und Rückgaben sind `i32`. Textfunktionen verwenden den exportierten linearen Speicher `memory`. Zeiger und Längen beziehen sich auf UTF-8-Bytes ohne Nullterminierung.

| Funktion | Verhalten |
|---|---|
| `register(ptr,len,token,admin)` | Nur während der WASM-Startfunktion. Registriert einen Unterbefehl von `/obsidian`. admin ≠ 0 erfordert Adminrechte. 1 bei Erfolg, sonst 0. |
| `is_admin()` | 1 bei einem Administrator während des eigenen Befehls, sonst 0. |
| `args(ptr,capacity)` | Kopiert Befehlsargumente ohne Befehlsnamen oder den Chattext. Gibt die Bytezahl zurück, bei Platzmangel oder Fehler −1. |
| `after(delay,token)` | Einmaliger Timer für denselben actor nach 1 bis 72.000 Ticks. 1 bei Erfolg. Beim Verlassen verfallen die Timer des Spielers. |
| `config(ptr,len,fallback)` | Liest eine Ganzzahl aus der optionalen Datei `<Modulname>.toml`. |
| `get(ptr,len,fallback)` | Liest eine gespeicherte Ganzzahl aus dem eigenen Datenbestand. |
| `put(ptr,len,value)` | Setzt eine Ganzzahl. 1 bei Erfolg. Die Laufzeit speichert Änderungen alle 100 Tick-Ereignisse in `<Modulname>.data.json`. |
| `ui(kind,ptr,len)` | Stellt einen Effekt für actor in die Warteschlange. 1 bestätigt die Aufnahme. Der Server prüft den Inhalt beim Anwenden. |

Die IDs für `ui` sind 1 für Chat, 2 für Aktionsleiste, 3 für Titel, 4 für Seitenleiste und 5 für Bossleiste. 6 öffnet eine GUI mit `Titel|item|item`, 7 vergibt `item|Name`, 8 vergibt Erfahrungspunkte als Dezimalzahl. 9 zeigt eine statische Figur mit `Name|x|y|z`. Ein leerer Text bei 9 entfernt sie.

## Grenzen

Die Laufzeit stellt weder WASI noch direkten Zugriff auf Dateien oder Netzwerk bereit. Installiere nur vertrauenswürdige Module, da sie das Spielgeschehen beeinflussen können. Bei einer WASM-Falle deaktiviert der Server das Modul bis zum nächsten Laden. Damit entfallen auch seine Vetos.

- Höchstens 16 Module zu je 512 KiB, ein linearer Speicher mit 2 MiB und eine Tabelle mit 1024 Elementen pro Modul.
- 50.000 Ausführungseinheiten pro Aufruf, maximal 32 Aufrufe der Text- und Timerfunktionen pro Ereignis. Ein Modul kann 16 Effekte mit je 160 Bytes puffern.
- Pro Modul höchstens 32 aktive Timer und vier fällige Ausführungen pro Tick. Weitere fällige Timer warten bis zum nächsten Tick.
- Acht Befehle pro Modul, 256 Bytes Befehlsargumente und 1024 Bytes Chattext. Doppelte Befehle zwischen Modulen verhindern das Laden.
- Schlüssel und Befehlsnamen verwenden 1 bis 32 Zeichen aus `a-z`, `0-9` und `_`. Konfiguration und Daten enthalten jeweils bis zu 64 Einträge in einer flachen Zuordnung von Schlüsseln zu Ganzzahlen und höchstens 8 KiB pro Datei.

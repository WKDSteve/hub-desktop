# Aktualisieren

## Nach Updates suchen

**Nach Updates suchen** in der Werkzeugzeile fragt GitHub nach den Apps und dem Hub selbst, je höchstens einmal am Tag. Eine Kachel mit neuerem Build sagt es.

## Eine App, alle Apps

**Aktualisieren** im Menü einer Kachel aktualisiert eine App. **Alles aktualisieren** aktualisiert alles, was hier geht, eins nach dem anderen. Eine Web-App wird in ihrem Klon gezogen; ein natives Programm aus seinem Release installiert, gegen seine Prüfsummen geprüft, nur auf einem privaten Rechner. Die Liste unter den Kacheln zeigt jeden Schritt.

## Ohne Klick

Unter **Optionen** hat **Automatische Updates** ein Kästchen für alle Apps und eines je installierter App. Alle sind leer, bis du eines setzt; der Hub sagt das einmal über den Kacheln. Mit einem gesetzten Kästchen sucht der Hub etwa alle sechs Stunden nach einem neueren Build. Er installiert ihn nur, solange die App geschlossen ist und seit fünf Minuten niemand etwas auf dieser Seite geändert hat, mit denselben Prüfungen wie der Knopf, und nie einen Build, dessen Attestierung sich nicht prüfen ließ. Eine laufende App wird nie beendet: das Update wartet, bis sie geschlossen ist, und die Optionen sagen, was gewartet hat und warum. Was installiert wurde, steht über den Kacheln, bis du es bestätigst. Der Hub selbst wird nie ohne Klick aktualisiert.

## Der Hub selbst

Unter **Optionen**, **Über** fragt **Hub auf Updates prüfen**, welche Releases es gibt. Nennt GitHub ein neueres, installiert **Hub aktualisieren** es: der Hub beendet sich, der neue startet, und diese Seite muss neu gekoppelt werden. Wo sich der Hub nicht selbst aktualisieren kann, sagt der Reiter Über, warum.

Im Terminal macht `hub-desktop update` dasselbe, ob der Hub läuft oder nicht. `hub-desktop update --check` sagt nur, ob es eine neuere Version gibt. `hub-desktop update --build` zieht den Klon des Hubs, baut ihn und installiert das Ergebnis. Solange ein Update im Terminal läuft, startet diese Seite keins.

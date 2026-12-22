# Aktualisieren

## Nach Updates suchen

**Nach Updates suchen** in der Werkzeugzeile fragt GitHub nach den Apps und dem Hub selbst, je höchstens einmal am Tag. Eine Kachel mit neuerem Build sagt es.

## Eine App, alle Apps

**Aktualisieren** im Menü einer Kachel aktualisiert eine App. **Alles aktualisieren** aktualisiert alles, was hier geht, eins nach dem anderen. Eine Web-App wird in ihrem Klon gezogen; ein natives Programm aus seinem Release installiert, gegen seine Prüfsummen geprüft, nur auf einem privaten Rechner. Die Liste unter den Kacheln zeigt jeden Schritt.

## Der Hub selbst

Im Reiter **Über** fragt **Hub auf Updates prüfen**, welche Releases es gibt. Nennt GitHub ein neueres, installiert **Hub aktualisieren** es: der Hub beendet sich, der neue startet, und diese Seite muss neu gekoppelt werden. Wo sich der Hub nicht selbst aktualisieren kann, sagt der Reiter Über, warum.

Im Terminal macht `hub-desktop update` dasselbe, ob der Hub läuft oder nicht. `hub-desktop update --check` sagt nur, ob es eine neuere Version gibt. `hub-desktop update --build` zieht den Klon des Hubs, baut ihn und installiert das Ergebnis. Solange ein Update im Terminal läuft, startet diese Seite keins.

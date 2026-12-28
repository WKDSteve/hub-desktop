# Die Reiter des Hubs

Die Leiste hat eine Zeile: das Logo, dann Apps, Testing, Optionen, das Menü Hilfe und Über, rechts Abmelden. Der Bereich vorn ist markiert. Jeder Bereich zeigt einen Teil des Hubs.

## Apps

Eine Kachel je App. **Installiert** enthält, was auf diesem Rechner ist; **Installieren oder herunterladen** den Rest samt Weg dorthin. Eine Werkzeugzeile unter der Leiste (nur unter Apps) hat den Filter (Taste `/`), **Neu suchen** (Taste `r`), **Nach Updates suchen** und **Alles aktualisieren**. Der Filter blendet Kacheln nach Namen aus; **Neu suchen** lässt den Hub den Rechner neu ansehen.

Unter den Kacheln zeigt **Updates** je App, was sich hier aktualisieren lässt, wie die letzte Aktualisierung ausging und was die Programme ausgaben. Es erscheint nur, wenn es etwas zu zeigen gibt; ein laufendes Update markiert Apps in der Leiste.

## Testing

Nur da, wenn es etwas zu zeigen gibt: ein Testing-Export-Ordner in `config.json` oder Hinweise des CI-Beobachters. Jedes Repository hat eine Ampel mit Wort, Farbe steht nie allein. Daneben steht, was jede Quelle sagt, wo sie lief und wie lange das her ist; eine schnelle Commit-Prüfung ist kein Beweis, ein bewiesener Baum ist einer. Ein späteres vollständiges Grün löst ein älteres Rot ab, weniger nicht; eine rote CI löst nur ein neuer CI-Lauf ab. **Rote Fälle** zeigt, was fehlschlug; **Laufen lassen …** bittet Testing, es laufen zu lassen.

## Optionen

Das Aussehen der Seite, ihre Sprache, der CI-Beobachter (an oder aus, Minuten zwischen zwei Runden) und die automatischen Updates.

## Über

Version und Build des Hubs, Repository und Lizenz, das neueste Versions-Release und die Aktualisierung des Hubs selbst. **Versionen** (auch im Menü Hilfe) kopiert das als Text.

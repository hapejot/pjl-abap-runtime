-- Finanz-Demo: Sachkonten und Buchungen mit Primärschlüssel und Startdaten (frei erfundene Beispieldaten).
-- Beträge (DEC) stehen als Text, wie die SQL-Spezifikation es für feste Genauigkeit vorsieht.
CREATE TABLE zkonto (
  konto TEXT NOT NULL,
  bezeichnung TEXT NOT NULL,
  kontoart TEXT NOT NULL,
  PRIMARY KEY (konto)
);
CREATE TABLE zbuchung (
  belegnr INTEGER NOT NULL,
  buchdat TEXT NOT NULL,
  btext TEXT NOT NULL,
  soll TEXT NOT NULL,
  haben TEXT NOT NULL,
  betrag TEXT NOT NULL,
  PRIMARY KEY (belegnr)
);
INSERT INTO zkonto (konto, bezeichnung, kontoart) VALUES ('1000', 'Kasse', 'A');
INSERT INTO zkonto (konto, bezeichnung, kontoart) VALUES ('1200', 'Bankkonto Girokonto', 'A');
INSERT INTO zkonto (konto, bezeichnung, kontoart) VALUES ('1600', 'Forderungen aus Lieferungen', 'A');
INSERT INTO zkonto (konto, bezeichnung, kontoart) VALUES ('1800', 'Eigenkapital', 'P');
INSERT INTO zkonto (konto, bezeichnung, kontoart) VALUES ('2000', 'Verbindlichkeiten aus Lieferungen', 'P');
INSERT INTO zkonto (konto, bezeichnung, kontoart) VALUES ('4000', 'Umsatzerloese', 'P');
INSERT INTO zkonto (konto, bezeichnung, kontoart) VALUES ('6000', 'Materialaufwand', 'A');
INSERT INTO zbuchung (belegnr, buchdat, btext, soll, haben, betrag) VALUES (1, '20261101', 'Einlage Eigenkapital', '1200', '1800', '50000.00');
INSERT INTO zbuchung (belegnr, buchdat, btext, soll, haben, betrag) VALUES (2, '20261102', 'Kasse Anfangsbestand', '1000', '1800', '500.00');
INSERT INTO zbuchung (belegnr, buchdat, btext, soll, haben, betrag) VALUES (3, '20261105', 'Warenlieferung Kunde 1', '1600', '4000', '3200.00');
INSERT INTO zbuchung (belegnr, buchdat, btext, soll, haben, betrag) VALUES (4, '20261110', 'Einkauf Material auf Ziel', '6000', '2000', '1800.00');
INSERT INTO zbuchung (belegnr, buchdat, btext, soll, haben, betrag) VALUES (5, '20261115', 'Zahlung Kunde 1', '1200', '1600', '3200.00');
INSERT INTO zbuchung (belegnr, buchdat, btext, soll, haben, betrag) VALUES (6, '20261120', 'Lieferant bezahlt', '2000', '1200', '1800.00');
INSERT INTO zbuchung (belegnr, buchdat, btext, soll, haben, betrag) VALUES (7, '20261125', 'Barverkauf', '1000', '4000', '250.00');
INSERT INTO zbuchung (belegnr, buchdat, btext, soll, haben, betrag) VALUES (8, '20261128', 'Bankgebuehren', '6000', '1200', '35.50');

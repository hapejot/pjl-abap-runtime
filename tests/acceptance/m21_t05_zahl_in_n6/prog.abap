REPORT ztest.
DATA lv_i TYPE i.
DATA lv_n TYPE n LENGTH 6.
DATA lv_c15 TYPE c LENGTH 15.
START-OF-SELECTION.
  " T5 n6=42, WRITE und Umwandlung nach c15 (SAP-Beleg)
  lv_n = 42.
  WRITE / lv_n.
  lv_c15 = lv_n.
  WRITE / lv_c15.
  " T5 i=-42 -> n6: Betrag, Vorzeichen entfällt (Regel)
  lv_i = -42.
  lv_n = lv_i.
  WRITE / lv_n.
  " T5 i=1234567 -> n6: links abgeschnitten (Regel)
  lv_i = 1234567.
  lv_n = lv_i.
  WRITE / lv_n.
  " T5 i=0 -> n6 (Regel)
  lv_n = 0.
  WRITE / lv_n.

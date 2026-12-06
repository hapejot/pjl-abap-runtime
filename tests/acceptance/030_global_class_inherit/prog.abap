REPORT zm30_erbe.
DATA lo_c TYPE REF TO zcl_a_child.
START-OF-SELECTION.
  CREATE OBJECT lo_c.
  lo_c->mv_basis = 5.
  WRITE / lo_c->mv_basis.

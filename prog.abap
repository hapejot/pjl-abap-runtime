REPORT zsy_args.
DATA lx_sy TYPE syst.


START-OF-SELECTION.
  lx_sy = sy.
  if lx_sy-argc = sy-argc.
    WRITE: / 'argc equal', lx_sy-argc.
  endif.

  write: / 'V1', lx_sy-arg0(20),
         / 'V2', lx_sy-arg1(20),
         / 'V3', lx_sy-arg2(20),
         / 'V4', lx_sy-arg3(20),
         / 'V5', lx_sy-arg4(20).

  write: / 'Datum', lx_sy-datum,
         / 'Uhrzeit', lx_sy-uzeit.

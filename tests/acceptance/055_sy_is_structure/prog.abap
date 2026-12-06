REPORT zsy_args.
DATA lx_sy TYPE syst.


START-OF-SELECTION.
  lx_sy = sy.
  if lx_sy-argc = sy-argc.
    WRITE / 'argc equal'.
  endif.

REPORT ztest.
DATA ls_flug TYPE zflug.
START-OF-SELECTION.
  UPDATE zflug SET ort = 'XYZ' WHERE carrid = 'LH'.

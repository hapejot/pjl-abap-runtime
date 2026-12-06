REPORT ztest.
* Die lokale Zeile hat eine Komponente ZUSATZ, die DFIES nicht kennt. Der Übersetzer meldet sie.
TYPES: BEGIN OF ty_dfies,
         tabname TYPE c LENGTH 30,
         fieldname TYPE c LENGTH 30,
         langu TYPE c LENGTH 1,
         position TYPE n LENGTH 4,
         offset TYPE n LENGTH 6,
         domname TYPE c LENGTH 30,
         rollname TYPE c LENGTH 30,
         checktable TYPE c LENGTH 30,
         leng TYPE n LENGTH 6,
         intlen TYPE n LENGTH 6,
         outputlen TYPE n LENGTH 6,
         decimals TYPE n LENGTH 6,
         datatype TYPE c LENGTH 4,
         inttype TYPE c LENGTH 1,
         reftable TYPE c LENGTH 30,
         reffield TYPE c LENGTH 30,
         precfield TYPE c LENGTH 30,
         authorid TYPE c LENGTH 3,
         memoryid TYPE c LENGTH 20,
         logflag TYPE c LENGTH 1,
         mask TYPE c LENGTH 20,
         masklen TYPE n LENGTH 4,
         convexit TYPE c LENGTH 5,
         headlen TYPE n LENGTH 2,
         scrlen1 TYPE n LENGTH 2,
         scrlen2 TYPE n LENGTH 2,
         scrlen3 TYPE n LENGTH 2,
         fieldtext TYPE c LENGTH 60,
         reptext TYPE c LENGTH 55,
         scrtext_s TYPE c LENGTH 10,
         scrtext_m TYPE c LENGTH 20,
         scrtext_l TYPE c LENGTH 40,
         keyflag TYPE c LENGTH 1,
         lowercase TYPE c LENGTH 1,
         mac TYPE c LENGTH 1,
         genkey TYPE c LENGTH 1,
         noforkey TYPE c LENGTH 1,
         valexi TYPE c LENGTH 1,
         noauthch TYPE c LENGTH 1,
         sign TYPE c LENGTH 1,
         dynpfld TYPE c LENGTH 1,
         f4availabl TYPE c LENGTH 1,
         comptype TYPE c LENGTH 1,
         lfieldname TYPE c LENGTH 132,
         ltrflddis TYPE c LENGTH 1,
         bidictrlc TYPE c LENGTH 1,
         outputstyle TYPE n LENGTH 2,
         nohistory TYPE c LENGTH 1,
         ampmformat TYPE c LENGTH 1,
         zusatz TYPE c LENGTH 2,
       END OF ty_dfies.
DATA lv_tab TYPE zrfc_tabname.
DATA lt_dfies TYPE STANDARD TABLE OF ty_dfies.
START-OF-SELECTION.
  lv_tab = 'VBAK'.
  IF 1 = 2.
    CALL FUNCTION 'DDIF_FIELDINFO_GET' DESTINATION 'ABAPC_OFFLINE'
      EXPORTING
        tabname = lv_tab
      TABLES
        dfies_tab = lt_dfies
      EXCEPTIONS
        internal_error = 1
        not_found = 2.
  ENDIF.
  WRITE / 'not translated'.

<img src="assets/rustygroups-256.png" width="96" alt="">

# RustyGroups

O zonă cu nume pe desktop, care grupează scurtături și fișiere. Este gândită ca addon pentru
[rustyfiles](https://github.com/gelenmedya/rustyfiles): un program separat, care stă imediat deasupra desktopului desenat de
rustyfiles (sau de Explorer) și sub toate celelalte ferestre, inclusiv după Win+D.

[English](README.md)

## Folosire

- După pornirea extensiei instalate, fă clic dreapta pe un loc liber de pe desktopul Windows și alege **RustyGroups - Zonă nouă**. În Windows 11, comanda poate fi în **Afișați mai multe opțiuni**. Zona se creează pe acel monitor și îi poți da imediat un nume. Dezinstalarea elimină comanda.
- Clic dreapta pe un element pentru meniul Windows sau pe bara de titlu pentru comenzile zonei.
- Clic pe un element sau pe spațiul liber din zonă. **Ctrl+A** selectează tot, **Ctrl+clic** schimbă selecția individuală, iar **Ctrl+C**, **Ctrl+X** și **Ctrl+V** copiază, decupează și lipesc fișiere. Lipirea se face în folderul afișat sau, pentru zonele de pe desktop, pe desktop și în zona aleasă. Pictogramele de sistem sunt excluse din transferuri.
- **F2** redenumește un singur fișier, folder sau o scurtătură. **Enter** confirmă, **Esc** anulează. Scurtătura își păstrează extensia și destinația.
- În vizualizarea listă sau detalii, opțiunea **Rânduri alternante** din meniul de vizualizare colorează discret fiecare al doilea rând din zonă.
- Selectează un element și apasă **Delete** pentru a-l muta în Coșul de reciclare. Ștergerea unei scurtături păstrează fișierul original. O pictogramă de sistem este doar eliminată din zonă.
- Selectarea unui element din zonă anulează selecția de pe desktop. Un clic pe desktop, chiar și pe un loc liber, sau în altă zonă anulează selecția din zona anterioară.
- Trage de titlu pentru a muta zona sau de margini pentru a o redimensiona. Toate cele patru laturi se pot alinia fără spații.
  În **Settings → Aliniere la** poți activa separat **Bara de activități**, **Marginile ecranului** și **Alte zone**.
  Toate trei sunt active implicit. Trage mai departe pentru a desprinde zona. Pentru a fixa poziția și dimensiunea, fă clic dreapta pe titlu și alege **Blochează zona**.
- **Settings → Icons & text → Margini (toate zonele)** reglează spațiul deasupra primului rând și sub ultimul rând pentru zonele existente și cele noi. **Default** restabilește aspectul inițial.
- Activează **Settings → Icons & text → Etichete desktop** pentru a folosi fontul și dimensiunea textului de pe desktop în toate cele trei moduri de afișare. Dezactivează opțiunea pentru a reveni la setările manuale.
- În **Icons & text** poți alege dimensiunea pictogramelor, spațierea, fontul și dimensiunea etichetelor pentru toată zona. În **Title bar** poți schimba poziția, alinierea și dimensiunea titlului.
- **Settings → Title bar** poziționează titlul sus sau jos. Cu dublu clic pe titlu, zona se restrânge sau se extinde.
- **Settings → Direcție restrângere** stabilește unde se strânge zona. **Automat** urmează marginea de sus sau de jos a ecranului ori a zonei de lucru, inclusiv bara de activități. Dacă zona atinge ambele margini sau niciuna, urmează poziția titlului. **În sus** și **În jos** păstrează direcția aleasă chiar și după mutare.
- **Colțuri:** dezactivează **Colțuri rotunjite** din Settings pentru margini drepte, inclusiv când zona este strânsă.
- În **View** alege pictograme, listă sau detalii. Lățimea se adaptează la cel mai lung nume. Când lărgești zona, lista continuă în coloane noi, de sus în jos. Într-un folder, clic pe antet pentru sortare.
- Trage de separatorul dintre coloane în listă sau în antetul detaliilor, chiar și într-o zonă blocată. Dublu clic pe separator sau **Auto-fit columns** restabilește lățimea automată. Fiecare zonă reține lățimile separat pentru listă și detalii.
- **Ordine:** trage iconița în alt loc din zonă; o linie albastră arată unde ajunge. La fel când vine de pe desktop sau din altă zonă.
  Într-un folder poți alege sortarea automată din **Sort by**. Pentru poziții fixe și spații libere, activează **Manual layout**.
- **Settings → Pictograme desktop** afișează separat în fiecare zonă Acest PC, Fișierele utilizatorului, Rețea, Coș de reciclare și Panou de control. Adăugarea de aici păstrează vizibilitatea pe desktop. Eliminarea unei pictograme mutate prin **Adaugă de pe desktop** o readuce pe desktop. Coșul de reciclare își actualizează automat pictograma.
- **Layouts:** salvează sau restaurează configurația zonelor ori importă setările din Portals. Fiecare filă devine o zonă separată.
- **Adăugare:** trage iconițe de pe desktop în zonă. Fișierele **rămân în folderul Desktop**; zona doar le ascunde de pe desktop
  (atributele „ascuns” și „sistem”), ca să nu apară de două ori.
- **This PC, Coșul de reciclare și scurtăturile tuturor utilizatorilor:** clic dreapta › Adaugă de pe desktop. (rustyfiles nu le lasă
  trase în afara desktopului.) Cele de sistem se ascund prin setarea Windows „Desktop icon settings”; cele din
  `C:\Users\Public\Desktop` cer o dată acordul administratorului, care dă contului tău doar dreptul de a le schimba atributele.
- **Aspectul zonei:** din **Settings** poți alege mărimea iconițelor, spațierea, fontul, culorile și opacitatea.
- Alege **Settings → Teme** pentru a încerca Ember, High Tide, Iris sau Linen. Temele incluse păstrează opacitatea zonei. **Follow RustyFiles** restabilește culorile și materialul aplicației.
- În **Edit colors…** alege culori sau scrie coduri hexazecimale. Dacă lași numele gol, modifici doar zona curentă. **Save as…** salvează culorile și opacitatea în **My themes**, pentru a le putea folosi și în alte zone.
- Temele incluse sunt protejate. Înlocuirea sau ștergerea unei teme proprii cere confirmare. Zonele existente își păstrează aspectul. Temele proprii se află în `themes.json`, lângă `config.json`.
- Trage o pictogramă din zonă înapoi pe desktop. Dacă zona afișează un folder, elementul se mută pe desktop. Ține apăsat Ctrl pentru copiere. Mutarea unei scurtături păstrează fișierul original la locul lui.
- **Deschidere:** dublu clic. Folderele se deschid în rustyfiles.
- **Mai multe zone:** clic dreapta pe bara de titlu › Zonă nouă. Fiecare are numele, poziția, opacitatea și modul ei. O iconiță se trage
  direct dintr-o zonă în alta. Clic dreapta › Șterge zona readuce fișierele ei pe desktop; ultima zonă nu se poate șterge.
- **Pornire automată:** clic dreapta › Pornește odată cu Windows. Oprită de la început; la dezinstalare se șterge singură.
- **Aspectul:** zonele urmează rustyfiles din mers: tema și culorile, accentul, materialul ferestrelor (Mica, Mica Alt, Acrylic, Solid, HyperGlass), fontul și mărimea textului. Fără fișierul de aspect
  al rustyfiles urmează tema și accentul din Windows. Opacitatea fiecărei zone rămâne a ta.
- **Limba:** clic dreapta › Limbă (Language). Automat înseamnă limba din rustyfiles, apoi cea din Windows.
- **Redenumire:** clic dreapta › Redenumește… (Enter păstrează, Esc renunță).
- **Opacitate:** clic dreapta › Settings › Opacitate, de la 0% la 100%. Se schimbă doar fundalul, nu și iconițele.
- **Strângere la titlu:** dublu clic pe titlu sau din meniu. Zona strânsă se deschide cât timp mouse-ul e pe ea.
- **Ascundere:** clic dreapta › Ascundere automată. Din zonă rămâne doar un contur slab până ajunge mouse-ul (sau un fișier
  tras) în locul ei. Dacă ai uitat unde e, pornește programul încă o dată: apare câteva secunde.
- **Clic dreapta › Alege folderul…:** zona afișează un folder în locul grupării; ce tragi atunci în ea se **mută** în acel folder (cu
  Ctrl se copiază).

La închidere (și la închiderea Windows) iconițele redevin vizibile pe desktop. Dacă programul a fost oprit forțat,
`rustygroups.exe --quit` sau următoarea pornire le readuce sub control.

Iconițele grupate rămân ascunse și cu „afișează fișierele ascunse” pornit; apar estompate pe desktop doar dacă se afișează și fișierele
de sistem protejate. O scurtătură a tuturor
utilizatorilor nu se vede pe desktop la niciunul dintre ei cât timp este într-o zonă.

Setările sunt în `%APPDATA%\rustygroups\config.json`.

Cu HyperGlass, zonele îndoaie imaginea vie a ecranului, ca ferestrele rustyfiles. Imaginea e doar desenată, nu se păstrează și nu se
trimite nicăieri. Înainte de Windows 11 24H2, zonele cu sticlă pot lipsi din capturile de ecran.

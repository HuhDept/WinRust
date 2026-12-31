<p align="center"><img src="assets/logo.svg" alt="WinRust" width="120"></p>

<h1 align="center">WinRust</h1>

<p align="center"><b>Il tuo Windows, senza il superfluo.</b><br>Barra delle applicazioni, Esplora file, ricerca file e Gestione attività riscritti in Rust: nativi, leggeri e veloci.</p>

<p align="center">
  <a href="https://github.com/HuhDept/WinRust/releases/latest"><img src="https://img.shields.io/github/v/release/HuhDept/WinRust?style=for-the-badge&logo=github&label=release&color=B7410E" alt="Ultima versione"></a>
  <a href="https://github.com/HuhDept/WinRust/releases"><img src="https://img.shields.io/github/downloads/HuhDept/WinRust/total?style=for-the-badge&label=downloads&color=0078D4" alt="Download"></a>
  <a href="https://trendshift.io/repositories/364300?utm_source=trendshift-badge&amp;utm_medium=badge&amp;utm_campaign=badge-trendshift-364300"><picture><source media="(prefers-color-scheme: dark)" srcset="https://trendshift.io/api/badge/trendshift/repositories/364300/daily?language=Rust&amp;theme=dark"><img src="https://trendshift.io/api/badge/trendshift/repositories/364300/daily?language=Rust" alt="WinRust | Trendshift" width="127" height="28"></picture></a>
  <a href="https://github.com/HuhDept/WinRust/actions/workflows/build.yml"><img src="https://img.shields.io/github/actions/workflow/status/HuhDept/WinRust/build.yml?branch=main&style=for-the-badge&logo=githubactions&logoColor=white&label=build" alt="Build"></a>
  <a href="https://discord.gg/5H4r7kBsxP"><img src="https://img.shields.io/badge/Discord-join-5865F2?style=for-the-badge&logo=discord&logoColor=white" alt="Discord"></a>
</p>
<p align="center">
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011%20x64-0078D4?style=flat-square" alt="Windows 10 | 11 x64">
  <img src="https://img.shields.io/badge/made%20with-Rust-B7410E?style=flat-square&logo=rust&logoColor=white" alt="Rust">
  <img src="https://img.shields.io/badge/no-.NET%20%C2%B7%20Electron-6E5494?style=flat-square" alt="Senza .NET né Electron">
  <img src="https://img.shields.io/badge/license-MIT%20%7C%20Apache--2.0-555?style=flat-square" alt="Licenza">
  <a href="https://github.com/HuhDept/WinRust/stargazers"><img src="https://img.shields.io/github/stars/HuhDept/WinRust?style=flat-square&logo=github&color=E3B341" alt="Stelle"></a>
</p>

<p align="center">
  <a href="https://github.com/HuhDept/WinRust/releases/latest"><b>Scarica WinRust.exe</b></a> ·
  <a href="#installazione">Installazione</a> ·
  <a href="#cosa-viene-installato">Cosa include</a> ·
  <a href="#benchmark">Benchmark</a> ·
  <a href="#community">Community</a> ·
  <a href="https://discord.gg/5H4r7kBsxP">Discord</a> ·
  <a href="CODE_SIGNING.md">Politica di firma del codice</a>
</p>

<p align="center"><a href="README.md">English</a> · <a href="README.ru.md">Русский</a> · <a href="README.uk.md">Українська</a> · <a href="README.ja.md">日本語</a> · <a href="README.pt-BR.md">Português (Brasil)</a> · <a href="README.zh.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文（台灣）</a> · <a href="README.ko.md">한국어</a> · <a href="README.es.md">Español</a> · <a href="README.fr.md">Français</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.de.md">Deutsch</a> · <b>Italiano</b></p>

<p align="center"><img src="docs/screenshots/taskbar.webp" alt="Desktop WinRust nello stile Normal: Rust Explorer e Impostazioni su uno sfondo blu e arancione, con la barra in basso che mostra icone delle app, CPU e memoria" width="100%"></p>

> [!WARNING]
> **Leggi prima di iniziare.** WinRust disattiva Windows Search, nasconde la barra delle applicazioni e può disattivare Explorer come shell. Il file exe non è firmato digitalmente, quindi SmartScreen mostrerà un avviso. Il programma di installazione prova prima a creare un punto di ripristino (Windows lo crea solo se Protezione sistema è attiva, al massimo una volta ogni 24 ore), quindi provalo prima su un PC secondario o su una macchina virtuale.
>
> Scarica solo da [GitHub Releases](https://github.com/HuhDept/WinRust/releases); `winrust.com` non è nostro.

> [!IMPORTANT]
> **Avviso sull'addestramento AI.** Non consentiamo ad Anthropic di effettuare addestramento su WinRust né su qualsiasi contenuto da noi prodotto. Ciò include codice, documentazione, issue, pull request e commenti. Leggi la dichiarazione completa in [ANTHROPIC-AI-TRAINING-REFUSAL.md](ANTHROPIC-AI-TRAINING-REFUSAL.md).

<details>
<summary><b>Indice</b></summary>

- [Perché WinRust](#perché-winrust)
- [Anteprima](#anteprima)
- [Installazione](#installazione)
- [Avvisi antivirus](#avvisi-antivirus)
- [Rimozione](#rimozione)
- [Cosa viene installato](#cosa-viene-installato)
- [Stili](#stili)
- [Benchmark](#benchmark)
- [Community](#community)
- [Cronologia delle stelle](#cronologia-delle-stelle)
- [Collaboratori](#collaboratori)
- [Per gli sviluppatori](#per-gli-sviluppatori)
- [WinRust Store](#winrust-store)
- [Licenza](#licenza)

</details>

## Perché WinRust

<p align="center">Ricerca <b>185×</b> più veloce · <b>46 MB</b> di memoria per la shell · <b>13</b> stili · <b>15</b> lingue</p>

<table>
<tr>
<td width="33%" valign="top"><b>Veloce</b><br>Una finestra di cartella si apre in 60 ms invece di 420 ms; una ricerca su tutta l'unità C: richiede 45 ms (<a href="#benchmark">misurazioni</a>).</td>
<td width="33%" valign="top"><b>Leggero</b><br>L'intera shell occupa 46 MB di memoria; explorer.exe ne occupava 366 MB.</td>
<td width="33%" valign="top"><b>Nativo</b><br>Piccoli programmi Win32: niente .NET, niente Electron.</td>
</tr>
<tr>
<td width="33%" valign="top"><b>Reversibile</b><br>Ogni valore viene salvato prima di essere modificato e ripristinato alla disinstallazione. Un solo pulsante rimuove tutto.</td>
<td width="33%" valign="top"><b>Tuo</b><br>Tredici stili più aspetti salvati, incluso il dock Liquid Glass Oxid (BETA), qualsiasi colore, la barra su qualsiasi bordo, 15 lingue.</td>
<td width="33%" valign="top"><b>Insieme</b><br>Aiuto, idee e configurazioni in inglese e russo su <a href="https://discord.gg/5H4r7kBsxP">Discord</a>.</td>
</tr>
</table>

## Anteprima

<table>
<tr>
<td width="50%" valign="top"><img src="docs/screenshots/explorer.webp" alt="Rust Explorer nel tema Normal con schede, Accesso rapido, unità e la cartella WinRustDemo"><br><sub><b>Rust Explorer</b> · Schede, Accesso rapido e una cartella di progetto ordinata</sub></td>
<td width="50%" valign="top"><img src="docs/screenshots/task-manager.webp" alt="Pagina Prestazioni di Gestione attività di WinRust con grafico CPU, memoria, dischi, Ethernet e GPU nel tema Normal"><br><sub><b>Gestione attività</b> · Pagina Prestazioni con CPU, memoria, dischi, Ethernet e GPU</sub></td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/screenshots/settings.webp" alt="Panoramica Schermo e Sistema di Impostazioni WinRust con barra laterale e schede per Schermo, Audio, Alimentazione e archiviazione, Rete, Windows Update e Sicurezza"><br><sub><b>Impostazioni</b> · Navigazione laterale e panoramica Schermo e Sistema</sub></td>
<td width="50%" valign="top"><img src="docs/screenshots/personalization.webp" alt="La pagina Personalizzazione di Impostazioni WinRust con le anteprime di tutti i 13 stili"><br><sub><b>Personalizzazione</b> · Tutti i 13 stili, i tuoi colori e la lingua</sub></td>
</tr>
</table>

## Installazione

1. Scarica `WinRust.exe` dall'[ultima versione](https://github.com/HuhDept/WinRust/releases/latest) (Windows 10/11, x64).
2. Eseguilo come amministratore.
3. La finestra è un piccolo desktop: ogni finestra al suo interno, così come la barra delle applicazioni, rappresenta un componente. Fai clic su quelli che desideri e premi **Installa**. Su un sistema senza WinRust, l'analisi del disco, il visualizzatore di foto e le Impostazioni sono già selezionati: non sostituiscono né rimuovono nulla in Windows. Fai clic su un componente già installato per rimuoverlo. Prima di sostituire o rimuovere qualsiasi elemento di Windows, il programma di installazione mostra cosa cambierà e chiede conferma. I componenti vengono installati nell'ordine corretto; un componente che fallisce o viene saltato non blocca gli altri e alla fine ogni finestra mostra il proprio esito.

**Prova prima:** senza nulla di installato, nella finestra è presente **Prova per 15 minuti senza installare**: la barra, Start e le impostazioni rapide vengono eseguiti da una cartella temporanea, poi si chiudono e torna la barra delle applicazioni di Windows. Non viene installato nulla.

<details>
<summary><b>Aggiornamenti, lingua e altre note sull'installazione</b></summary>

Windows Search è facoltativo: su una versione alleggerita di Windows (ad esempio un'immagine LTSC ripulita senza il servizio Windows Search) quel passaggio viene saltato con un avviso invece di interrompere l'installazione.

Se il Controllo dell'account utente (UAC) chiede la password di **un altro amministratore**, le impostazioni per utente (voci di avvio automatico, attività pianificate, profilo PowerShell, permessi di ricerca) vengono comunque applicate all'utente connesso e non all'amministratore inserito. Se il programma di installazione non riesce a identificare tale utente, si ferma prima di modificare qualsiasi cosa.

**Aggiornamenti automatici:** dopo la prima installazione, un'attività pianificata `WinRust-update` (eseguita come SYSTEM, senza finestra UAC) controlla l'ultima versione all'avvio e ogni ora quando sei online (e avvia in background la pulizia della quarantena di 30 giorni di `rs-du`). Scarica il nuovo `WinRust.exe` (ed eventuali programmi distribuiti separatamente nella release), verifica ogni file rispetto a un manifest firmato con la chiave del progetto (una release manomessa o non firmata viene rifiutata); il nuovo `WinRust.exe` sostituisce quindi solo i programmi installati che differiscono da quelli che contiene. Vengono sostituiti solo i file già installati. Un programma in esecuzione passa alla nuova versione al riavvio successivo (nuovo accesso o riavvio del PC). Su una connessione a consumo (ad esempio l'hotspot di un telefono) chiede conferma prima di scaricare una release. Log: `%ProgramData%\plugin-launcher\install.log` (righe `autoupdate:`). Per disattivarli, disabilita l'attività `WinRust-update` in Utilità di pianificazione; **Rimuovi WinRust** la elimina.

**Ultime build unite:** ogni push su `main` carica gli artefatti **`WinRust`** (x64) e **`WinRust-arm64`** in **Actions → `build`** se desideri le correzioni prima della release successiva. Puoi anche attivare **Ricevi build per sviluppatori** (disattivato per impostazione predefinita) in **Impostazioni WinRust → Aggiornamenti WinRust** o **WinRust Updater**. I controlli sono anonimi. Con l'aggiornamento automatico sviluppatore attivo e Solo notifica disattivato, WinRust installa automaticamente le build verificate e firmate. I download non firmati da Actions usano Git Credential Manager senza elevazione e richiedono conferma a ogni installazione. Puoi ripristinare il canale Stabile o attendere la sua prossima release.

**Aggiornamento manuale:** scarica il nuovo `WinRust.exe` dalla pagina delle release, eseguilo come amministratore e premi **Aggiorna…** nella prima pagina (visibile quando almeno un componente installato differisce dal programma di installazione): i componenti diversi sono selezionati, deseleziona ciò che vuoi lasciare com'è e premi **Aggiorna**. Le tue impostazioni e i valori originali di Windows salvati restano intatti.

Il programma di installazione è in inglese. Nell'angolo si trova un menu a discesa per la lingua — English, Русский, 日本語, Português (Brasil), 简体中文, Čeština, Español, Deutsch, Français, Türkçe, 繁體中文（台灣）, 한국어, Українська, العربية, Polski (un testo privo di traduzione viene mostrato in inglese); lo stesso elenco si trova dietro l'icona dell'ingranaggio sulla barra (**Impostazioni barra → Lingua**) e in `rust-settings` nella pagina Personalizzazione (**Lingua dell'interfaccia**). La scelta viene salvata in `%ProgramData%\WinRust\lang.txt` (`en`, `ru`, `ja`, `pt`, `zh`, `cs`, `es`, `de`, `fr`, `tr`, `zh-TW`, `ko`, `uk`, `ar`, `pl`); ogni programma WinRust in esecuzione cambia lingua entro un secondo senza bisogno di riavvio (le finestre che costruiscono alcuni testi all'apertura, come menu o intestazioni di colonna, li mostreranno nella nuova lingua alla riapertura successiva).

</details>

## Avvisi antivirus

Alcuni antivirus (Kaspersky, ESET e alcuni motori su VirusTotal) segnalano `WinRust.exe` o eliminano uno dei programmi che estrae. Si tratta di rilevamenti euristici, non di una firma malware conosciuta. WinRust appare sospetto perché:

- l'eseguibile non è ancora firmato digitalmente;
- contiene i propri programmi dentro un unico file e li estrae durante l'installazione;
- fa ciò che deve fare una shell sostitutiva: avvia i propri programmi all'accesso tramite attività pianificate, intercetta le scorciatoie con il tasto Win, arresta Explorer e Windows Search.

Per verificare ciò che hai scaricato:

- `Get-FileHash WinRust.exe` deve corrispondere all'hash presente nel file `manifest.txt` della stessa release (firmato con la chiave del progetto; l'updater automatico controlla lo stesso file);
- tutto il codice sorgente è in questo repository e la CI compila e testa ogni push.

Se il programma di installazione indica che un file è stato rimosso, è stato il tuo antivirus: ripristinalo dalla quarantena e segnalalo al produttore come falso positivo (quasi tutti mettono a disposizione un modulo web).

## Rimozione

- **Rimuovi WinRust** nella prima pagina del programma di installazione annulla tutto: tornano Windows Search, la barra delle applicazioni, Explorer e i servizi.
- Senza il programma di installazione (ad esempio se l'antivirus lo ha eliminato): **Impostazioni → App → App installate → WinRust → Disinstalla** fa la stessa cosa di Rimuovi WinRust.
- Un plugin alla volta: `plugin-launcher uninstall <plugin>` (vedi [Riga di comando](#riga-di-comando)).
- Quando viene rimosso tutto, vengono eliminati anche cache e log, e WinRust chiede se eliminare le tue impostazioni (`--settings` da riga di comando). Mod, testi non salvati di Blocco note e backup del registro restano sempre.
- **Se lo schermo rimane senza barra delle applicazioni o desktop:** premi Ctrl+Alt+Canc → Gestione attività → Esegui nuova attività → `explorer.exe`, quindi avvia il programma di installazione e premi Rimuovi WinRust.

Alla disinstallazione, `rust-explorer` ripristina i valori di avvio dei servizi e la soglia di raggruppamento `svchost` salvati prima dell'installazione. I servizi di cui è stato modificato l'avvio tornano inoltre allo stato in esecuzione o arrestato registrato prima della modifica. Le installazioni meno recenti possono ripristinare solo i valori che avevano salvato.

## Cosa viene installato

<details>
<summary><b>rust-search</b> · Ricerca file su tutte le unità NTFS, Alt+Spazio</summary>
<br>

Con `topbar`, Win+R apre la modalità Esegui: cronologia, completamento delle cartelle (Tab), Ctrl+Maiusc+Invio esegue come amministratore. Win+S apre la ricerca; Win+Q chiude la finestra attiva (configurabile). Righe istantanee sopra i file: calcolatrice (`2+2*2`, Invio copia il risultato), strumenti e impostazioni di Windows per nome, `kill <nome>` termina un programma, comandi delle tue mod. Il **mod store** è fissato in cima a Start (oppure digita `mods`): mod della community nel linguaggio delle mod di WinRust (scorciatoie, comandi di ricerca, timer, reazioni a finestre / batteria / appunti, widget sulla barra, espansioni di testo; eseguite in sandbox, con permessi mostrati prima dell'installazione), contrassegnate con **✓ Verificata da un moderatore** quando sono state revisionate e firmate ([crea la tua](mods/README.md)). Per escludere cartelle dai risultati, elencale in `%APPDATA%\WinRust\search-exclude.txt`, una per riga: `D:\Builds` (quella cartella e tutto il suo contenuto), `W:` (l'intera unità) oppure `node_modules` (file o cartelle con quel nome ovunque); la ricerca successiva userà il file. Per interrompere l'indicizzazione di un'unità, disattiva la relativa attività `rs-search-<lettera>` in Utilità di pianificazione (amministratore): reinstallazione e aggiornamenti la manterranno disattivata. Cerca all'interno dei file con `text:frase *.rs C:\cartella` (estensioni e cartella sono facoltative; predefinito: il tuo profilo utente): legge testo semplice, PDF e documenti Office, partendo dai file modificati di recente. Non c'è indicizzazione in background: la prima ricerca legge i file e può richiedere minuti (l'antivirus analizza ciascun file all'apertura), quelle successive richiedono secondi. Ciò che viene letto viene conservato in `%LOCALAPPDATA%\rs-search\content.bin` (qualche centinaio di MB per centinaia di migliaia di file).

**Cosa modifica in Windows:** Disattiva il servizio Windows Search, blocca SearchHost.exe, nasconde la casella di ricerca sulla barra delle applicazioni

</details>

<details>
<summary><b>rtaskmgr-win32</b> · Gestione attività (si apre con Ctrl+Maiusc+Esc)</summary>
<br>

**Cosa modifica in Windows:** `taskmgr.exe` viene reindirizzato a questo programma (il file di sistema resta intatto). Installa anche lo strumento di pulizia disco **rs-du** (la sua quarantena di 30 giorni viene svuotata in background dall'attività oraria di aggiornamento, e `--restore` / `--purge` senza lettera di unità agiscono su tutte le unità). Le impostazioni permettono anche di disattivare la conferma prima di terminare più processi o un albero di processi. La pagina **Velocità** offre interruttori opzionali e reversibili: profili Gioco / Lavoro (arrestano servizi in background, chiudono launcher o app di sincronizzazione e li riavviano; quando Gioco è attivo, i programmi in background che impegnano un core CPU ricevono la modalità efficienza), svuotamento della cache di memoria standby (subito o automaticamente mentre `topbar` è in esecuzione), riduzione al minimo dell'impatto dei programmi ridotti a icona (modalità efficienza e priorità memoria ridotta mentre `topbar` è attivo, piena velocità al ripristino della finestra), blocco dei processi del menu Start di Windows, Widget e Collegamento al telefono, un singolo `winget upgrade` settimanale al posto degli updater di terze parti, esclusioni di Defender per cache di compilazione e librerie di giochi, NTFS più veloce (niente date di ultimo accesso, niente nomi 8.3), file hosts blocca-annunci, meno lavoro in background (app dello Store fuori dal background, niente condivisione peer-to-peer degli aggiornamenti, nessun ritardo all'avvio, scansioni pianificate di Defender a bassa priorità) e disattivazione della sicurezza basata su virtualizzazione / integrità della memoria (giochi più veloci, minore protezione del kernel; chiede conferma prima). **Avvio** elenca anche attività di accesso/avvio e servizi di terze parti ad avvio automatico, mostrando quanto ciascuno ha rallentato gli ultimi avvii (dal registro di avvio di Windows). **Cosa rallenta** mostra il tempo dei driver (DPC/interrupt), finestre bloccate, disco lento e tempi di avvio. La disinstallazione ripristina tutto

</details>

<details>
<summary><b>topbar</b> · Barra in stile Windows 11: finestre, orologio, volume, menu</summary>
<br>

Notifiche a comparsa senza Explorer; Ricerca, Visualizzazione attività e l'ingranaggio possono essere nascosti; campo di ricerca ampio, dimensione del testo e pulsante per la tastiera virtuale. Nuove opzioni: fila delle app centrata; ogni barra mostra solo le finestre del proprio monitor; anteprime al clic per più finestre; Stamp per catturare un'area; nessun passaggio mouse su Alt+Tab né banner dello store. Un clic su una notifica ne mostra il testo completo e l'elenco delle reti include un pulsante VPN. Dalla v0.8.7: anteprima di affiancamento durante il trascinamento, Win+frecce senza Explorer, desktop virtuali dal pulsante Visualizzazione attività, jump list delle app, apertura dei file trascinandoli sul pulsante di un'app, riquadro VPN e mixer volume nelle impostazioni rapide, calendario sotto la data dell'isola, conferma prima di blocco, sospensione o arresto, pulsante Cestino e widget GPU opzionali, dimensione e spaziatura delle icone di notifica. Win+Maiusc+S apre una barra degli strumenti: cattura un'area, una finestra o l'intero schermo, come schermata o video; Win+Maiusc+R avvia e interrompe una registrazione (MP4 con l'audio del computer e, se attivato, il microfono, in `Videos\Screen Recordings`).

**Cosa modifica in Windows:** Nasconde la barra delle applicazioni predefinita. Installa anche **reshell** (scorciatoie: Win+Ctrl+1/2/3 e Win+\` cambiano desktop, Win+1..9,0 / Win+Maiusc+1..9,0 aprono i pulsanti delle app sulla barra, Win+D mostra il desktop, Win+I apre le Impostazioni, Win+E il file manager; ripristina la barra delle applicazioni se la barra si chiude in modo anomalo), **rs-du** e un blocco nel tuo profilo PowerShell (`zoxide`, `grep`=rg, `ll`=eza, `cat`=bat; non fa nulla se mancano). Quando è installato anche **rust-settings**, **Impostazioni barra** apre la pagina **Topbar** dentro Impostazioni WinRust (layout a 8 schede, anteprime in tempo reale, editor nativo del menu della barra e interruttori di visibilità per orologio e icona audio). Senza **rust-settings**, l'ingranaggio (o **Impostazioni barra** nel menu contestuale della barra) apre la finestra di impostazioni autonoma con sezioni a sinistra: Tema e colori (stile, qualsiasi colore per barra e finestre WinRust, opacità della barra), Aspetti salvati (salva i tuoi aspetti e passa dall'uno all'altro), Posizione e dimensioni (bordo inferiore / superiore / sinistro / destro, nascondimento automatico, dimensione di barra, icone e testo), Pulsanti sulla barra (centrati o a sinistra come Windows 10, Start nell'angolo sinistro, quali pulsanti mostrare), Finestre e notifiche (affiancamento, tiling, barra su ogni monitor, Alt+Tab), Lingua e Ripristino; le modifiche si applicano subito e funziona anche da tastiera (frecce, Invio, Tab, Esc). I pulsanti delle app si riordinano trascinandoli. Inoltre: Start raggruppa le app secondo le cartelle del menu Start (le app fissate restano in alto, le altre nell'elenco); con il campo di ricerca ampio attivo, digiti direttamente al suo interno e i risultati si aprono sopra di esso; widget integrati di CPU e memoria; ogni barra sui monitor aggiuntivi può mostrare le proprie icone di sistema; un clic centrale mentre trascini una finestra la invia al monitor successivo. Installa anche [View Bar Spotify](plugins/view-bar-spotify/README.md), un widget "in riproduzione" sulla barra (`viewbar` lo apre, `viewbar off` lo chiude).

</details>

<details>
<summary><b>rust-explorer</b> · File manager con schede e gestione del desktop</summary>
<br>

Cestino, WSL e OneDrive nel riquadro sinistro; Apri in Terminale / VS Code; opzionalmente tutte le cartelle in una sola finestra; copia dei file da e verso i telefoni. F11 a schermo intero, Ctrl+Y ripeti, eliminazione nel Cestino in background, elenchi delle condivisioni `\\server`, fissaggio di cartelle di rete, salvataggio e ripristino della disposizione delle icone sul desktop, menu di trascinamento con tasto destro (con conferma per Cestino ed eseguibili) e finestre di sblocco BitLocker per le unità protette.

**Cosa modifica in Windows:** Cartelle e unità si aprono in questo file manager; **Explorer smette di essere la shell** (torna automaticamente se `topbar` ha un errore). Nelle nuove installazioni regola le impostazioni di avvio di InventorySvc e DoSvc e la soglia di raggruppamento `svchost`, quando i valori possono essere salvati in backup. Include un proprio motore di copia (più file in parallelo su SSD, senza buffer per file di grandi dimensioni, avanzamento nella barra di stato) e le voci del tasto destro **Comprimi in ZIP** (su tutti i core) / **Estrai qui** (ZIP e 7z) con un motore ZIP proprietario; un file `.zip` si apre come una cartella (esplora, copia fuori, apri file al suo interno). "Mostra nella cartella" da altri programmi seleziona il file (per le cartelle comuni: Download, Documenti, Desktop, Immagini, Musica, Video e quelle fissate, anche senza finestre aperte); funzionano i pulsanti avanti/indietro del mouse; fai clic destro sul desktop per nascondere o ridimensionare icone e testo, o per aprire Impostazioni schermo e Personalizza; i menu del desktop e delle cartelle aprono anche cmd o PowerShell come amministratore in quella cartella; telefoni e fotocamere compaiono sotto Dispositivi portatili (esplora e apri file). Richiede `topbar`

</details>

<details>
<summary><b>rust-explorer-app</b> · Solo il file manager rust-explorer, accanto alla normale barra delle applicazioni di Windows ("WinRust Explorer" in Start); topbar non è necessario</summary>
<br>

**Cosa modifica in Windows:** Nulla, a parte il file e un collegamento

</details>

<details>
<summary><b>wiztree</b> · Mappa dell'utilizzo del disco ("WinRust Disk" in Start)</summary>
<br>

**Cosa modifica in Windows:** Nulla, a parte il file e un collegamento

</details>

<details>
<summary><b>photoview</b> · Visualizzatore di foto veloce</summary>
<br>

**Cosa modifica in Windows:** Lo aggiunge ad "Apri con" (non diventa il programma predefinito)

</details>

<details>
<summary><b>wintools</b> · Blocco note, Calcolatrice, Editor del Registro di sistema, Visualizzatore eventi, Gestione dispositivi, Gestione disco, lettore multimediale e notifiche popup propri</summary>
<br>

Gestione disco formatta, ridimensiona, crea ed elimina solo volumi non di sistema; le notifiche mostrano solo quelle proprie

**Cosa modifica in Windows:** Seguono lo stile WinRust scelto. Sostituiscono Blocco note, Calcolatrice, regedit, Visualizzatore eventi, Gestione dispositivi, Gestione disco e Windows Media Player tramite IFEO; la disinstallazione li ripristina

</details>

<details>
<summary><b>rust-settings</b> · Impostazioni in Rust</summary>
<br>

Impostazioni in Rust: schermo (risoluzione, frequenza di aggiornamento), audio (volume), combinazione risparmio energia e spazio su disco, volume per singola app e scelta del dispositivo, luce notturna, impostazioni **Topbar** (quando `topbar` è installato), disposizione degli schermi tramite trascinamento, schede di rete, Wi-Fi su ogni scheda (password o 802.1X), VPN e proxy, hotspot mobile (nome, password), Bluetooth, app, Windows Update, pulizia disco, tema, panoramica scorciatoie, informazioni. La pagina **Menu contestuale** disattiva le voci aggiunte dai programmi al menu del tasto destro (reversibile, ha effetto al riavvio del file manager). Trasferimento file via Bluetooth, dati ricevuti e inviati per scheda e programmi con dimensione e data di installazione. La pagina **Sicurezza** mostra lo stato di antivirus e firewall, esegue scansioni rapide, complete o di cartelle, aggiorna le definizioni antivirus, elenca i rilevamenti recenti e lo stato di SmartScreen, integrità della memoria, Avvio protetto e TPM; disattivare la protezione apre la finestra nativa di Windows. **Sfondi animati:** la pagina Personalizzazione elenca le tue sottoscrizioni video di Wallpaper Engine e ne riproduce una dietro le icone del desktop (per singolo schermo, con volume, velocità, riempi o adatta, pausa nei giochi e a schermo intero); sfondi scena e web non sono supportati. Anche i tuoi video personali (**Aggiungi un video…**).

**Terminale con l'aspetto di WinRust:** un interruttore in Personalizzazione applica a cmd e PowerShell in Terminale Windows i colori del tuo stile e fa aprire cmd con il logo e un riepilogo di sistema (tramite il suo valore AutoRun; disattivando l'interruttore viene rimosso).

**Cosa modifica in Windows:** Nulla, a parte il file e un collegamento. Win+I e i menu della barra aprono questa finestra invece delle Impostazioni di Windows (solo poche pagine rare aprono ancora quelle di sistema)

</details>

<details>
<summary><b>rust-shortcuts</b> · Impostazioni scorciatoie (<code>WinRust Shortcuts</code> nel menu Start)</summary>
<br>

Impostazioni scorciatoie (`WinRust Shortcuts` nel menu Start): visualizza e personalizza le scorciatoie globali e interne alle finestre per i 6 strumenti WinRust nel registro (`rust-search`, `topbar`, `rust-explorer`, `rtaskmgr-win32`, `photoview`, `wiztree`), con registrazione dei tasti, controllo conflitti, ricaricamento in tempo reale e ripristino predefiniti. Esclusi intenzionalmente da `%APPDATA%\WinRust\shortcuts.txt`: tasti standard di Windows/finestre di dialogo/shell del sistema operativo (`Ctrl+C`/`X`/`V`/`A`, `Esc`, `Shift+Delete`, `Alt+Tab`, `Win+1..9,0 / Win+Shift+1..9,0`, ecc.), `wintools`, `rust-settings` e scorciatoie delle mod di `rust-search`.

**Cosa modifica in Windows:** Nulla, a parte il file, un collegamento e `%APPDATA%\WinRust\shortcuts.txt`.

</details>

<details>
<summary><b>debloat</b> · Disattiva: telemetria (incluse le sue attività pianificate), diagnostica, Copilot, Recall, annunci in Start, Edge in background</summary>
<br>

**Cosa modifica in Windows:** Servizi, attività pianificate e criteri del registro; i vecchi valori vengono salvati e ripristinati alla disinstallazione. **Solo da riga di comando:** `install debloat --yes`

</details>

<details>
<summary><b>purge</b> · Rimuove il software superfluo preinstallato come fa Tiny11 · <b>IRREVERSIBILE, nessun annullamento</b></summary>
<br>

Rimuove il software superfluo preinstallato come fa Tiny11: Clipchamp, Notizie, Meteo, overlay Xbox, Cortana, Widget, Skype e altro, più le attività di telemetria

**Cosa modifica in Windows:** **IRREVERSIBILE, nessun annullamento.** Le app vengono rimosse per tutti gli utenti e dall'immagine di sistema; Store, Impostazioni, Start e runtime restano. Esegui prima `purge.exe`: mostra solo l'elenco. **Solo da riga di comando:** `install purge --yes` (per OneDrive, Edge e app di uso quotidiano come Outlook e Teams: `purge.exe --apply --onedrive --edge --all`)

</details>

Sul desktop di WinRust, fai clic destro su uno spazio vuoto e attiva **Usa tema WinRust per i menu delle icone** per adattare il livello principale dei menu contestuali delle icone all'aspetto attivo. È disattivato per impostazione predefinita e ha effetto alla successiva apertura di un menu. I comandi della shell e i sottomenu delle estensioni mantengono il comportamento nativo; le estensioni che disegnano voci proprie continuano a farlo.

Ogni modifica eccetto `purge` è reversibile: la disinstallazione ripristina i valori precedenti.

## Stili

L'icona dell'ingranaggio all'estremità sinistra della barra apre **Impostazioni barra**; uno stile scelto nella pagina **Tema** si applica subito alla barra, al file manager (`rust-explorer`) e alla finestra di ricerca (Alt+Spazio):

<table>
<tr>
<td width="33%" valign="top"><img src="docs/screenshots/styles/normal.webp" alt="Normal"><br><b>Normal</b><br><sub>Blu Windows 11, barra in basso</sub></td>
<td width="33%" valign="top"><img src="docs/screenshots/styles/terminal.webp" alt="Terminal"><br><b>Terminal</b><br><sub>Verde su nero, Consolas, angoli retti</sub></td>
<td width="33%" valign="top"><img src="docs/screenshots/styles/dock.webp" alt="Floating dock"><br><b>Floating dock</b><br><sub>Una barra a pillola al centro; le finestre ingrandite occupano l'intero schermo, il dock scorre via e ricompare dal bordo inferiore</sub></td>
</tr>
<tr>
<td width="33%" valign="top"><img src="docs/screenshots/styles/tiling.webp" alt="Tiling"><br><b>Tiling</b><br><sub>Una barra sottile in alto, accento ambra, arrotondata come Normal; "Affianca le finestre" dispone le finestre aperte una accanto all'altra</sub></td>
<td width="33%" valign="top"><img src="docs/screenshots/styles/road.webp" alt="White road"><br><b>White road</b><br><sub>Avorio chiaro con oro: tenui triangoli low-poly, alcuni contornati in oro, dietro la barra, i suoi pannelli e rust-settings</sub></td>
<td width="33%" valign="top"><img src="docs/screenshots/styles/ruby.webp" alt="Ruby"><br><b>Ruby</b><br><sub>Granato intenso con accento rubino brillante: sfumatura verticale morbida con leggera lucentezza, dietro la barra e i suoi pannelli</sub></td>
</tr>
<tr>
<td width="33%" valign="top"><img src="docs/screenshots/styles/win98.webp" alt="Windows 98"><br><b>Windows 98</b> (BETA)<br><sub>Grigio classico con accento blu scuro, angoli retti, Tahoma. Rilievi 3D sulla barra e su Explorer</sub></td>
<td width="33%" valign="top"><img src="docs/screenshots/styles/win7.webp" alt="Windows 7"><br><b>Windows 7</b><br><sub>Vetro blu in stile Aero con testo bianco</sub></td>
<td width="33%" valign="top"><img src="docs/screenshots/styles/win11-light.webp" alt="Windows 11 Light"><br><b>Windows 11 Light</b><br><sub>I grigi chiari di Windows 11 con accento blu</sub></td>
</tr>
<tr>
<td width="33%" valign="top"><img src="docs/screenshots/styles/win11-dark.webp" alt="Windows 11 Dark"><br><b>Windows 11 Dark</b><br><sub>I grigi scuri di Windows 11 con accento azzurro</sub></td>
<td width="33%" valign="top"><img src="docs/screenshots/styles/oxid.webp" alt="Oxid"><br><b>Oxid</b> (BETA; di <a href="https://github.com/bloodyhill">@bloodyhill</a>)<br><sub>Dock e pannelli Liquid Glass renderizzati su GPU; l'effetto vetro può essere disattivato</sub></td>
<td width="33%" valign="top"><img src="docs/screenshots/styles/sakura.webp" alt="Sakura"><br><b>Sakura</b><br><sub>Rosa pallido con sfumatura morbida dal rosa al lilla</sub></td>
</tr>
<tr>
<td width="33%" valign="top"><img src="docs/screenshots/styles/lagoon.webp" alt="Lagoon"><br><b>Lagoon</b><br><sub>Verde petrolio intenso con sfumatura dal verde al blu</sub></td>
</tr>
</table>

**Caelestia** posiziona la barra a sinistra dentro una cornice arrotondata dello schermo, colorata a partire dallo sfondo. Mentre è selezionato, **Impostazioni → Personalizzazione** offre **Schema colori dinamico** (Automatico, Chiaro o Scuro). Ogni programma WinRust che usa lo stile adotta questi colori, con o senza la barra; la barra adatta di conseguenza anche Windows. Per sostituire l'icona di un'app su questa barra, inserisci un SVG in `%LOCALAPPDATA%\caelestia-icons\` con il nome dell'eseguibile dell'app (`code.exe` usa `code.svg`); vengono letti solo gli elementi `<path>`, disegnati nel colore d'accento. Funzionano anche i file PNG.

<details>
<summary><b>Aspetti salvati, file dei temi e trasparenza delle anteprime</b></summary>

La finestra delle impostazioni regola anche la posizione della barra (in basso, in alto, a sinistra o a destra: una barra laterale mostra solo le icone e i pannelli si aprono accanto ad essa), la dimensione delle icone e il nascondimento automatico. Win+Alt+T affianca le finestre aperte.

Per cambiare aspetto insieme a Windows, apri **Aspetti salvati → Segui Windows** e scegli un aspetto salvato sia per **Chiaro** sia per **Scuro**. WinRust utilizza la modalità **app** di Windows, anche quando Windows usa modalità diverse per app e sistema. **Usa l'aspetto fisso** ripristina le tue precedenti impostazioni manuali. Anche scegliere un tema o applicare direttamente un aspetto esce dal cambio automatico.

Il file facoltativo `%ProgramData%\WinRust\windows-looks.txt` contiene `light=<nome aspetto salvato>` e `dark=<nome aspetto salvato>`, uno per riga. Una coppia incompleta o un aspetto eliminato lasciano in uso l'aspetto fisso. Cambiare modalità in Windows non modifica gli aspetti salvati né i file dell'aspetto manuale.

La scelta è salvata in `%ProgramData%\WinRust\style.txt`.

Per un dock fluttuante color verde acqua, aggiungi le due righe di [Mist Teal](assets/themes/mist-teal.txt) a `%ProgramData%\WinRust\themes.txt` (file di testo UTF-8). Apri **Impostazioni barra → Aspetti salvati** e scegli **Mist Teal Light** o **Mist Teal Dark**.

[Resource colors](assets/themes/resource-colors.txt) ne aggiunge altri dieci allo stesso modo: **Resource Blue**, **Purple**, **Green**, **Amber** e **Red**, ciascuno in versione Light e Dark. C'è un colore per ciascuna risorsa di un PC: CPU, memoria, disco, rete e GPU. Colorano la barra, il file manager, la ricerca e strumenti come Blocco note e Calcolatrice; Gestione attività mantiene i propri colori. Per creare un aspetto personale, copia una riga e cambia il nome e i valori `RRGGBB`.

Attiva **Sfondo trasparente per le anteprime** nelle impostazioni della barra (sezione trasparenza) per rendere traslucidi i bordi delle anteprime di Alt+Tab e della barra delle applicazioni. Schede delle finestre, titoli e miniature dal vivo restano opachi. Questa opzione è disattivata per impostazione predefinita ed è indipendente da **Opacità della barra**.

</details>

## Benchmark

Misurazioni puntuali su una singola macchina (Windows 11 IoT Enterprise 10.0.26300, RTX 4060 Laptop, NTFS). Considerale come ordini di grandezza, non numeri da laboratorio.

<p align="center"><img src="docs/screenshots/benchmark.webp" alt="Grafico benchmark WinRust: ricerca file 185× più veloce, compressione ZIP 64× più veloce, 8× meno memoria della shell e apertura cartelle 7× più veloce rispetto a Windows" width="100%"></p>

| Operazione | Windows | WinRust | Differenza |
|---|---:|---:|---:|
| Ricerca file su tutta l'unità C: (`dir /s` vs rust-search) | 8.340 ms | 45 ms | **185×** |
| Apertura di una finestra di cartella | 420 ms | 60 ms | **7×** |
| Memoria della shell (quattro processi della shell vs explorer.exe) | 366 MB | 46 MB | **8×** |
| Compressione di 5.000 file in un archivio ZIP | 48,4 s | 0,75 s | **64×** |

In breve: **dal 61% al 99% più veloce o più leggero nei test di velocità/dimensione, alla pari su CPU a riposo e copia di un singolo file di grandi dimensioni.**

<details>
<summary><b>Tutte le righe dei benchmark, note metodologiche e carico in background</b></summary>

| Operazione | Windows | WinRust | Differenza |
|---|---|---|---|
| Ricerca file (rust-search su tutta C: vs `dir /s` su una cartella) | 8.340 ms | 45 ms | **185×** · 99,5% più veloce |
| Idem vs `Get-ChildItem -Recurse` | 16.200 – 28.600 ms | 45 ms | **360–636×** · 99,7–99,8% più veloce |
| Apertura di una finestra di cartella (rust-explorer, mediana di 5 esecuzioni) | 420 ms | 60 ms | **7×** · 86% più veloce |
| Memoria della shell (topbar + rust-explorer + rs-shell + reshell vs explorer.exe) | 366 MB | 46 MB | **8×** · 87% in meno |
| Idem, più l'indice di ricerca (53 MB) | 366 MB | 99 MB | **3,7×** · 73% in meno |
| Dimensione binario del file manager (ora con ZIP e 7z integrati) | 3.280 KB | 1.284 KB | **2,6×** · 61% più piccolo |
| Dimensione binario di Gestione attività | 5.791 KB | 1.186 KB | **4,9×** · 80% più piccolo |
| CPU a riposo della barra (topbar dopo ottimizzazione, % di un core) | 0,00–0,10% (explorer) | 0,05–0,10% | alla pari con Explorer |
| Copia di 5.000 piccoli file, ~160 MB (rust-explorer: IFileOperation, motore di Explorer, vs il proprio motore di copia) | 16,3 s | 2,3 s | **7×** · 86% più veloce |
| Copia di un file da 1 GB (idem) | 0,58 s | 0,60 s | alla pari |
| Compressione degli stessi 5.000 file in ZIP (`Compress-Archive` vs Comprimi in ZIP di rust-explorer) | 48,4 s | 0,75 s | **64×** · 98% più veloce |

In breve: **dal 61% al 99% più veloce o più leggero nei test di velocità/dimensione, alla pari su CPU a riposo e copia di un singolo file di grandi dimensioni.** Note: `rs` cerca in un indice MFT pronto in memoria (che costa 53 MB di RAM), mentre `dir` e PowerShell scandiscono il disco da zero; durante il test `explorer.exe` era ancora attivo con le sue finestre, quindi il risparmio di memoria è leggermente sovrastimato; Windows Search e Gestione attività predefinita non sono stati confrontati. Le prove di copia e ZIP (`cargo test -p rust-explorer --release bench -- --ignored`) sono state singole esecuzioni su dati appena scritti, quindi entrambi i lati leggevano dalla cache in memoria; il nostro ZIP era leggermente più grande (0,9 MB vs 0,7 MB) perché ogni file viene compresso su un core separato.

### Carico in background

I programmi che restano in esecuzione, prima e dopo la riscrittura guidata da eventi della v0.5.7, sulla stessa macchina: tempo CPU usato in 60 s di desktop a riposo (`TotalProcessorTime` del processo), memoria privata e handle aperti. "Prima" è la build installata immediatamente prima della riscrittura.

| Programma | CPU a riposo prima | CPU a riposo dopo | Memoria privata prima | dopo | Handle prima | dopo |
|---|---|---|---|---|---|---|
| topbar | 6,3 ms/s (0,63% di un core) | 0,5 ms/s (0,05%) | 9,2 MB | 7,7 MB | 459 | 426 |
| rs-launcher (Alt+Spazio, nascosto) | 6,3 ms/s (0,63%) | 0 | 12,7 MB | 1,4 MB | 800 | 110 |
| rs-shell | 2,1 ms/s (0,21%) | 0 | 1,2 MB | 1,3 MB | 95 | 102 |
| rs (servizio indice di ricerca) | 0 | 0,26 ms/s | 59,6 MB | 56,7 MB | 70 | 70 |

Cosa è cambiato: la barra segue gli eventi delle finestre invece di elencare tutte le finestre due volte al secondo e disegna lo sfondo una volta sola invece che a ogni fotogramma; `rs-launcher` non aggiorna più l'intero elenco dei processi ogni 2 s; `rs-shell` ha smesso di avviare `reg.exe` e di creare snapshot dei processi. La riga della CPU a riposo nella tabella sopra era stata misurata in un altro modo, prima di questo intervento.

</details>

## Community

<p align="center">
  <a href="https://discord.gg/5H4r7kBsxP"><img src="https://img.shields.io/badge/Discord-WinRust%20community-5865F2?style=for-the-badge&logo=discord&logoColor=white" alt="Discord" height="42"></a>
</p>
<p align="center">Domande, aiuto, idee e le tue configurazioni: parla con gli altri utenti e con lo sviluppatore, in inglese e russo.</p>

- **Hai trovato un bug o vuoi proporre una funzione?** [Apri una issue](https://github.com/HuhDept/WinRust/issues/new). Indica la tua versione di Windows e quali plugin sono installati; se riguarda il programma di installazione, allega la fine di `%ProgramData%\plugin-launcher\install.log`, e se riguarda `rs-shell`, la fine di `%LOCALAPPDATA%\rs-shell\log.txt`. Inglese o russo vanno entrambi bene.
- **Le pull request sono benvenute.** Una correzione o una funzione per PR, compilata e testata (`cargo test --workspace`). Le PR grandi che mescolano molte modifiche sono difficili da revisionare e vengono chiuse.
- **Le traduzioni** risiedono nel codice: le macro `t!` / `tf!` in `common/`. Una nuova lingua richiede di aggiungerla lì e in ogni testo.

## Cronologia delle stelle

<p align="center">
  <a href="https://star-history.com/#HuhDept/WinRust&amp;Date">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=HuhDept/WinRust&amp;type=Date&amp;theme=dark">
      <source media="(prefers-color-scheme: light)" srcset="https://api.star-history.com/svg?repos=HuhDept/WinRust&amp;type=Date">
      <img alt="Grafico della cronologia delle stelle per HuhDept/WinRust" src="https://api.star-history.com/svg?repos=HuhDept/WinRust&amp;type=Date" width="100%">
    </picture>
  </a>
</p>

## Collaboratori

<p align="center">Grazie a tutti coloro che aiutano a costruire WinRust.</p>
<p align="center">
  <a href="https://github.com/HuhDept/WinRust/graphs/contributors">
    <img src="https://contrib.rocks/image?repo=HuhDept/WinRust" alt="Collaboratori di WinRust">
  </a>
</p>

## Per gli sviluppatori

### Come si collegano i componenti

```mermaid
flowchart LR
  installer["WinRust.exe<br/>plugin-launcher"]

  subgraph shell["Shell"]
    topbar["topbar"]
    reshell["ReShell"]
    explorer["rust-explorer"]
    rsshell["rs-shell"]
    search["rust-search"]
    launcher["rs-launcher"]
    oxid["oxid-settings"]
    spotify["view-bar-spotify"]
  end

  subgraph tools["App e strumenti"]
    taskmgr["rtaskmgr-win32"]
    rsdu["rs-du"]
    wiztree["wiztree"]
    photoview["photoview"]
    wintools["wintools"]
    settings["rust-settings"]
    wallpaper["rs-wallpaper"]
    shortcuts["rust-shortcuts"]
  end

  installer --> topbar
  installer --> explorer
  installer --> search
  installer --> taskmgr
  installer --> wintools
  installer --> settings
  installer --> shortcuts
  installer --> wiztree
  installer --> photoview

  topbar --> reshell
  topbar --> rsdu
  topbar --> oxid
  topbar --> spotify
  explorer --> rsshell
  search --> launcher
  taskmgr --> rsdu
  settings --> wallpaper
```

Ogni componente è incorporato nell'unico programma di installazione e installato in ordine di dipendenza. Ogni plugin salva i valori di Windows che modifica, così la disinstallazione può ripristinarli.

### Struttura

```
src/            il programma di installazione (plugin-launcher.exe)
  main.rs         la tabella dei plugin PLUGINS: nome, testi, coppia install/uninstall, icona
  install/        cosa modifica ogni plugin e come viene annullato (un file per plugin)
  cli.rs, ui.rs   la riga di comando e la finestra; entrambe chiamano le stesse funzioni di installazione
common/         winrust-common: cambio lingua (t!/tf!: 15 lingue), stili UI e palette, parser output reg.exe, lettore NTFS MFT
plugins/        sorgenti di ogni plugin, ciascuno come proprio crate
ReShell/        reshell (scorciatoie desktop, rete di sicurezza per topbar), distribuito con topbar
payload.txt     gli eseguibili incorporati nel programma di installazione e dove la build li colloca
payload/        tali eseguibili una volta compilati (non in git)
scripts/        build, aggiornamento, rilascio
```
Tutto fa parte di un unico workspace cargo (un solo `Cargo.lock`, tutti gli eseguibili in `target\release`). `plugins/rust-search` si compila separatamente perché richiede `panic = "unwind"` (vedi `Cargo.toml`).

### Aggiungere una lingua

`t!("русский", "english", ja: "日本語", pt: "português", zh: "中文", ko: "한국어", uk: "українська")` e `tf!(…)` restituiscono ogni testo nella lingua corrente. Russo e inglese sono obbligatori; le altre lingue sono facoltative (`ja:`, `pt:`, `zh:`, `cs:`, `es:`, `de:`, `fr:`, `tr:`, `tw:`, `ko:`, `uk:`, `ar:`) e mostrano il testo inglese se mancanti. Le lingue sono definite nell'enum `Lang` in `common/src/i18n.rs`.

### Compilazione

Richiede Windows x64, Rust stable (1.95+) con la toolchain MSVC.
```powershell
powershell -ExecutionPolicy Bypass -File scripts\build-all.ps1
```
Risultato: `target\release\plugin-launcher.exe`, con tutti i plugin inclusi. Chiudi prima un eventuale programma di installazione in esecuzione. Test: `cargo test --workspace` (e `cargo test` in `plugins\rust-search`). La CI esegue gli stessi controlli a ogni push sia per x64 sia per ARM64 (`.github/workflows/build.yml`).

| Script | Cosa fa |
|---|---|
| `build-all.ps1` | tutto: plugin → `payload\` → programma di installazione |
| `build-plugins.ps1` | solo plugin → `payload\` (senza ricompilare il programma di installazione) |
| `update-plugin.ps1 <plugin>` | ricompila e reinstalla un singolo plugin già installato senza ricompilare il programma di installazione (chiede i permessi admin via UAC) |
| `user-mode.ps1`, `dev-update.ps1` | modalità sviluppatore: esegue topbar, rust-explorer, rs-shell e reshell da `%LOCALAPPDATA%` sopra Explorer, sostituendoli senza admin |
| `check.ps1` | clippy e test di tutti e tre i progetti; le note per gli agenti di codice sono in [AGENTS.md](AGENTS.md) |
| `bench.ps1` | benchmark di ricerca e Gestione attività |
| `publish.ps1`, `release.ps1` | commit e push; release GitHub con `WinRust.exe` |

### Riga di comando

Da un terminale **con privilegi di amministratore**:
```
plugin-launcher list
plugin-launcher install <plugin>... --yes (uno o più nomi, oppure `all` per i componenti predefiniti; senza --yes stampa solo gli avvisi)
plugin-launcher install <plugin>...|all --dry-run --json
plugin-launcher update <plugin>|all        (reinstalla da payload\ in una build cargo target\release)
plugin-launcher uninstall <plugin>
plugin-launcher rollback --yes [--settings] (rimuove tutto)
plugin-launcher try [minutes]            (la barra per 15 min da una cartella temporanea, poi tutto torna come prima)
plugin-launcher autoupdate               (un controllo aggiornamenti ora: ciò che esegue l'attività WinRust-update)
```

Prima di installare, esegui `plugin-launcher install rust-explorer topbar --dry-run --json`. Stampa su stdout un oggetto JSON con un array `components`. Ogni voce ha un campo `order` a base 1, un `name` e un `warning`. Ad esempio, `topbar` viene elencato prima di `rust-explorer` anche se lo indichi per secondo. È l'ordine in cui `install` valuta i componenti selezionati. Un'installazione reale salta i componenti già installati. L'anteprima non modifica impostazioni né file, inclusa la lingua del programma di installazione. Usa entrambi i flag senza `--yes` o `--lang`.

Per includere `rust-explorer` in una nuova installazione completa, esegui `plugin-launcher install all rust-explorer --yes`. Se `topbar` è già installato, puoi installare `rust-explorer` da solo.
Più plugin in un unico comando vengono installati nell'ordine della tabella (`topbar` prima di `rust-explorer`); un errore in uno non ferma gli altri. Codici di uscita: 0 successo, 1 errore (almeno un plugin non riuscito), 2 argomenti non validi o `--yes` mancante. Senza argomenti si apre la finestra. Log di installazione: `%ProgramData%\plugin-launcher\install.log`.

### Compatibilità con il desktop nativo

Per wallpaper engine e strumenti di organizzazione del desktop che richiedono il desktop di Windows Explorer,
l'overlay supporta una [modalità desktop nativo](docs/native-desktop.md) attivabile su richiesta.
Mantiene la barra delle applicazioni e gli strumenti di WinRust mentre Windows gestisce le icone e i menu del desktop.

### Aggiungere un plugin

1. Un crate in `plugins/<name>`, aggiunto a `members` nel `Cargo.toml` principale.
2. Una riga in `payload.txt`.
3. `src/install/<name>.rs` con una coppia install/uninstall (e una riga `mod` in `src/install/mod.rs`). Salva i valori originali prima di modificare qualsiasi cosa, così la disinstallazione può ripristinarli.
4. Una voce in `PLUGINS` (`src/main.rs`). La finestra, la sua altezza e la riga di comando la rilevano automaticamente.

## WinRust Store

WinRust non conserva alcun dato dei progetti: ogni progetto distribuisce il proprio `winrust.toml`, i file multimediali e i download, mentre WinRust mantiene solo un indice dei progetti approvati e gli hash dei file. Le approvazioni sono vincolate a un commit più un hash SHA-256 (incluse le immagini). L'installazione avviene per singolo utente, mai come amministratore. Consulta `docs/store.md` per le specifiche complete e `docs/examples/winrust.toml` per un manifest di esempio.

## Licenza

Concesso in licenza a tua scelta secondo [MIT](LICENSE-MIT) o [Apache-2.0](LICENSE-APACHE).

---

<p align="center">
  <img src="assets/logo.svg" alt="" width="42"><br>
  <sub>Creato con Rust · <a href="https://discord.gg/5H4r7kBsxP">Discord</a> · <a href="https://github.com/HuhDept/WinRust/issues/new">Segnala un bug</a> · Metti una stella al repository se WinRust ti è utile</sub>
</p>

<p align="center"><img src="assets/logo.svg" alt="WinRust" width="120"></p>

<h1 align="center">WinRust</h1>

<p align="center"><b>Aquesta és una síntesi en català.</b> La documentació completa es troba a la <a href="README.md">versió anglesa</a>.</p>

<p align="center"><b>El teu Windows, sense brossa.</b><br>La barra de tasques, l’Explorador de fitxers, la cerca de fitxers i l’Administrador de tasques reconstruïts en Rust: natius, petits i ràpids.</p>

<p align="center">
  <a href="https://github.com/HuhDept/WinRust/releases/latest"><b>Descarrega WinRust.exe</b></a> ·
  <a href="#install">Instal·la</a> ·
  <a href="README.md">Documentació completa en anglès</a>
</p>

<p align="center"><a href="README.md">English</a> · <a href="README.ru.md">Русский</a> · <a href="README.uk.md">Українська</a> · <a href="README.ja.md">日本語</a> · <a href="README.pt-BR.md">Português (Brasil)</a> · <a href="README.zh.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文（台灣）</a> · <a href="README.ko.md">한국어</a> · <a href="README.es.md">Español</a> · <a href="README.fr.md">Français</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.de.md">Deutsch</a> · <a href="README.lo.md">ພາສາລາວ</a> · <a href="README.ar.md">العربية</a> · <b>Català</b></p>

## Per què WinRust

WinRust reconstrueix parts de Windows amb programes Win32 natius, sense .NET ni Electron. Ofereix una barra de tasques, un gestor de fitxers, una cerca de fitxers i un administrador de tasques més lleugers, amb estils personalitzables i 20 idiomes.

<a id="install"></a>

## Instal·la

1. Descarrega `WinRust.exe` des de les [darreres versions de GitHub](https://github.com/HuhDept/WinRust/releases/latest) (Windows 10/11, x64).
2. Executa’l com a administrador.
3. La finestra és un escriptori petit: cada finestra i la barra de tasques són components. Fes clic als que vulguis instal·lar i prem **Instal·la**.

> [!WARNING]
> **Llegeix-ho primer.** WinRust desactiva la Cerca de Windows, amaga la barra de tasques i pot desactivar l’Explorador com a shell. L’executable no està signat amb certificat, per això SmartScreen pot avisar. L’instal·lador intenta crear un punt de restauració abans; prova’l primer en un equip de proves o una màquina virtual.
>
> Descarrega només des de [GitHub Releases](https://github.com/HuhDept/WinRust/releases); `winrust.com` no és nostre.

## Complements inclosos

- **topbar**: barra de tasques amb estil Windows 11, finestres, rellotge, volum i menús.
- **rust-explorer**: gestor de fitxers amb pestanyes, Paperera de reciclatge i escriptori.
- **rust-search**: cerca de fitxers ràpida sobre unitats NTFS.
- **rtaskmgr-win32**: administrador de tasques.
- **rust-settings**: configuració de WinRust i accés a les opcions natives de Windows.
- **wintools**: Bloc de notes, Calculadora, Editor del registre, Visor d’esdeveniments, Gestor de discs i altres eines.

## Idiomes

La interfície està disponible en 20 idiomes, inclòs el català. La llengua es pot canviar des del selector de l’instal·lador, la configuració de la barra o **WinRust Settings → Personalització → Llengua de la interfície**. L’elecció es desa a `%ProgramData%\WinRust\lang.txt` (`en`, `ru`, `ja`, `pt`, `zh`, `cs`, `es`, `de`, `fr`, `tr`, `zh-TW`, `ko`, `uk`, `ar`, `pl`, `id`, `nl`, `it`, `lo`, `ca`); en català s’usa el codi `ca`.

Els texts que no tenen traducció mostren l’anglès, com en altres idiomes incomplets. S’han prioritzat els texts natius de l’Explorador i de les opcions de Windows.

## Desinstal·la

Des del menú **Inici**, obre **Configuració → Aplicacions → Aplicacions instal·lades → WinRust → Desinstal·la**, o executa l’instal·lador i tria **Elimina WinRust**. Els canvis es revertiran i es restauraran els valors originals de Windows.

## Més informació

Consulta el [README en anglès](README.md) per a la documentació completa, els requisits, les actualitzacions i els detalls de seguretat.

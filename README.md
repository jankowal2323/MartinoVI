# MartinoVI

*Windows x64 Xbox Series compatibility layer tuned for AMD handhelds (Lenovo Legion Go, Ryzen Z1 Extreme). A fork of [VODKA](https://github.com/skuza-oss/vodka) by skuza, with ideas from [larp-amd](https://github.com/iceboerg00/larp-amd) by iceboerg00.*

MartinoVI to fork [VODKA](https://github.com/skuza-oss/vodka) (skuza i współtwórcy), czyli samodzielnej warstwy zgodności z Xbox Series na Windows x64, wywodzącej się z `larp`. Cel MartinoVI: uruchamianie **własnej, legalnej kopii** gry na przenośnym PC z APU AMD (testowane na Lenovo Legion Go: Ryzen Z1 Extreme, Radeon 780M, 16 GB RAM) przy 720p/30 FPS.

**To repozytorium i paczki wydań nie zawierają plików gry, kodu gry, zasobów, zapisów, cache ani zastrzeżonych binariów SDK.** Grę dostarczasz sam z własnej kopii. Projekt nie jest powiązany z twórcą ani wydawcą gry. Nie zawiera i nie będzie zawierać obejść zabezpieczeń (DRM, ochrona przed kopiowaniem).

## Stan projektu

Eksperymentalny. Wyniki zmierzone na Legion Go (720p, FSR 3.1 Quality, ray tracing włączony) opisuje [LEGION_GO.md](LEGION_GO.md):

| | Wynik |
|---|---|
| Start gry (przygotowanie pipeline'ów) | **14 s** zamiast ponad 2 h |
| Otwarty świat, mediana klatki | 33,5 ms (≈30 FPS) |
| Otwarty świat, średni FPS | ok. 16, przycięcia od braku RAM |

**30 FPS w otwartym świecie nie jest jeszcze osiągnięte.** Główną blokadą jest pamięć: na APU GPU i CPU dzielą jeden RAM. Szczegóły, znane problemy i ryzyka są w [LEGION_GO.md](LEGION_GO.md).

## Co zmienia MartinoVI względem VODKA

- **`prepare-shaders --prepare-mode played`**: kompiluje poza grą dokładnie te pipeline'y, które gra rysowała we wcześniejszych sesjach, tą samą ścieżką co start gry. Gra wczytuje je potem z dysku zamiast kompilować w menu.
- **`LARP_PIPELINE_MEMORY_GATE=commit`**: liczba wątków kompilacji zależy od zapasu commit (RAM + plik stronicowania), jak w larp-amd, a nie od wolnego fizycznego RAM. Na 16 GB wolny RAM w grze spada poniżej 1 GB, co trzymało kompilację na 1 wątku.
- **`LARP_FSR_VERSION`** = `auto` | `4` | `3.1` | `2`: wybór wersji FSR. Pomiary kosztu na RDNA 3 są w LEGION_GO.md.
- **`LARP_FRAMETIME_LOG=<plik.csv>`** i `scripts/frametime_stats.py`: czasy klatek i zużycie pamięci, a z nich średni FPS, 1% low i przycięcia.
- **`scripts/legion-go-run.ps1`**: profil Legion Go (720p/30 lub 1080p/30, FSR, ray tracing, DRED, budżety pamięci). Ścieżki tylko dla NVIDIA (DLSS, Frame Generation, Reflex) są w nim wyłączone.
- **`tools/ffxbench`**: osobny benchmark kosztu FSR 2 / 3.1 / 4 na danej karcie.
- Nazwa programu: `martinovi.exe`, `martinovi-launcher.exe`. Aktualizacje launchera pochodzą z wydań tego repozytorium.

## Szybki start (Legion Go)

1. Pobierz `martinovi-win64.zip` i `SHA256SUMS.txt` z wydań tego repozytorium. Sprawdź sumę: `Get-FileHash -Algorithm SHA256 .\martinovi-win64.zip`. Rozpakuj poza folderem gry.
2. Pobierz Direct3D 12 Agility SDK i FidelityFX (sumy SHA-256 są przypięte w skrypcie):
   ```powershell
   .\scripts\get-runtimes.ps1 -Components D3D12,FSR
   ```
3. Raz przetłumacz shadery: `.\martinovi.exe prepare-shaders "<folder gry>"`.
4. Uruchom grę:
   ```powershell
   .\scripts\legion-go-run.ps1 -Game '<folder gry>\<plik wykonywalny>' -Profile 720p -Fsr 3.1
   ```
5. Po każdej dłuższej sesji odśwież cache pipeline'ów, żeby nowe miejsca nie kompilowały się w trakcie gry:
   ```powershell
   .\martinovi.exe prepare-shaders --prepare-mode played
   ```

Instrukcja launchera, sterowania, modów i wszystkich opcji pochodzi z VODKA: [docs/UPSTREAM-VODKA-README.md](docs/UPSTREAM-VODKA-README.md).

## Budowanie ze źródeł

Potrzebne: Rust przez rustup (wersja w `rust-toolchain.toml`), Visual Studio Build Tools z obsługą C++ x64 i Windows SDK, x64 DirectX Shader Compiler. Launcher wymaga też Node.js 24, pnpm 11 i WebView2, a instalator NSIS.

```powershell
cargo build --release -p larp          # target\release\martinovi.exe
.\scripts\check.ps1                    # testy runtime'u i launchera
.\scripts\build-release.ps1            # paczka ZIP, instalator i sumy kontrolne w dist\
```

Trzymaj folder `shader-replace` obok `martinovi.exe`, a `D3D12\` (Agility SDK) obok pliku wykonywalnego.

## Licencja i autorzy

MartinoVI jest na licencji **GPL-3.0-or-later**, tak jak VODKA. Patrz [LICENSE](LICENSE). Kod osób trzecich zachowuje swoje oryginalne informacje o licencji. Każde wydanie binarne jest publikowane razem z pełnym odpowiadającym mu kodem źródłowym w tym repozytorium.

- **[VODKA](https://github.com/skuza-oss/vodka)**, autor **skuza** i współtwórcy: baza tego forka, czyli cała warstwa zgodności, launcher, shadery i narzędzia. Pełna lista autorów i projektów, z których korzysta VODKA (VIctory, XCL, larp/CNF, larpcity/larp, Community Enhanced larp, Darner, VI-Ultrawide, OceanDrive, GIMZZY, MiniXS, Boxon i inni), jest w [docs/UPSTREAM-VODKA-README.md](docs/UPSTREAM-VODKA-README.md#license-and-credits).
- **[larp-amd](https://github.com/iceboerg00/larp-amd)**, autor **iceboerg00** i współtwórcy: pomysł bramki kompilacji opartej na zapasie commit oraz poprawki i doświadczenia z kartami AMD.
- Historia zmian VODKA: [CHANGELOG.md](CHANGELOG.md).

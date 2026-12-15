# VODKA na Lenovo Legion Go (Ryzen Z1 Extreme)

Stan: **wersja robocza** na gałęzi `legion-go`. Sekcje oznaczone *nie zmierzone* czekają na pomiary w grze.

## Sprzęt testowy

| | |
|---|---|
| Urządzenie | Lenovo Legion Go (83E1) |
| CPU / GPU | Ryzen Z1 Extreme, 8C/16T Zen 4; Radeon 780M-class iGPU (RDNA 3, 12 CU), PCI `1002:15BF` |
| Pamięć | 16 GB LPDDR5X, z czego 3 GB zarezerwowane jako UMA „VRAM” (Windows widzi 12,7 GB) |
| Sterownik | AMD 32.0.23044.19 |
| System | Windows 11 (build 26300) |
| Gra | plik wykonywalny Series X/S w wersji 1.0.2.1 (wspierana przez VODKA), profil konsoli `series-s` |

## Upscaling: FSR 4 vs FSR 3.1 vs FSR 2 (zmierzone)

### Co jest w paczce `FSR 4.zip`

| Plik | Wersja | Podpis | SHA-256 |
|---|---|---|---|
| `amd_fidelityfx_upscaler_dx12.dll` | 4.0.2.0 | **brak podpisu** | `9123F83739E7BB39…` (pełny w `tools/ffxbench/SHA256SUMS-fsr4.txt`) |
| `amd_fidelityfx_framegeneration_dx12.dll` | 3.1.5.45326 | brak podpisu | `A6F0021A1C8F3F51…` |
| `amd_fidelityfx_dx12.dll` (loader) | 1.0.2.45326 | brak podpisu | `6BF0D4F89611FF3C…` |
| `OptiScaler.dll` + XeSS + D3D12Core | OptiScaler 0.7.9 | OptiScaler brak, XeSS/D3D12Core podpisane | — |

Upscaler 4.0.2 to **nieoficjalny build ścieżki INT8** (modele `fsr4_model_v07_i8_pass1…12`), skompilowany przez osobę trzecią z kodu `FidelityFX-SDK_WithFSR4`. Nie da się go porównać z sumą kontrolną AMD. VODKA go **nie dołącza** i nie pobiera; użytkownik może wskazać własny plik.

Oficjalny, podpisany FidelityFX SDK 2.4.0 (pobierany przez `get-runtimes.ps1` z przypiętym SHA-256) na tym GPU oferuje tylko **FSR 3.1.6 i 2.3.4**. FSR 4 (FP8) jest tam wyłącznie dla RDNA 4.

### Koszt na GPU (ms na klatkę, `tools/ffxbench`, znaczniki czasu D3D12)

Warunki: zasilacz podłączony, tryb mocy Legion Space bez zmian, GPU rozgrzane (stan ustalony po kilku minutach obciążenia). Dostawcy przeplatani paczkami po 10 klatek, więc wszyscy mierzeni w tym samym stanie zegarów. 200 klatek po 30 rozgrzewkowych na przypadek. Dane wejściowe syntetyczne (szum + gradient), więc koszt FSR 3.1/2 w grze może być nieco inny. Koszt FSR 4 zależy głównie od rozdzielczości wyjściowej.

| Wyjście | Render | FSR 4.0.2 INT8 (śr. / p99) | FSR 3.1.5 (śr. / p99) | FSR 2.3.4 (śr. / p99) |
|---|---|---|---|---|
| 1280×720 | 1280×720 (natywne AA) | 5,49 / 6,74 | 3,95 / 5,15 | 3,07 / 4,21 |
| 1280×720 | 853×480 (Quality) | 4,91 / 6,14 | 2,12 / 2,41 | 1,68 / 1,79 |
| 1280×720 | 640×360 (Performance) | 4,73 / 6,02 | 1,55 / 1,84 | 1,26 / 1,40 |
| 1920×1080 | 1280×720 (Quality) | 11,13 / 13,28 | 5,29 / 6,58 | 4,26 / 5,28 |
| 1920×1080 | 1114×626 (Balanced) | 10,91 / 12,33 | 4,49 / 5,38 | 3,64 / 4,28 |
| 1920×1080 | 960×540 (Performance) | 10,07 / 11,37 | 3,59 / 4,54 | 2,95 / 3,37 |
| 1920×1080 | 640×360 (Ultra Perf.) | 9,91 / 11,10 | 2,81 / 3,25 | 2,38 / 2,53 |

Pamięć kontekstu (zgłaszana przez FFX): FSR 4: 47 MB (720p) / 77 MB (1080p); FSR 3.1: 56 / 125 MB; FSR 2: 76 / 168 MB.

Na zimnym GPU (pierwszy przebieg) oficjalny FSR 3.1.6 kosztował 3,42 ms przy 720p→1080p, a po kilku minutach 5,21 ms. **Spadek zegarów pod stałym obciążeniem to ok. 35%** i trzeba go wliczać w budżet.

### Wnioski

- **FSR 4 INT8 działa na Z1 Extreme**, ale przy wyjściu 1080p zjada ~10–11 ms, czyli ok. 1/3 budżetu 33,3 ms. Przy 30 FPS i 1080p to nierealne obok renderu gry.
- Przy wyjściu 720p FSR 4 kosztuje ~5 ms, ok. 3 ms więcej niż FSR 3.1 Quality. To opcja tylko wtedy, gdy gra ma zapas.
- **Ścieżka domyślna: FSR 3.1** (oficjalny, podpisany). FSR 4 to opcja przełączana, na pliku wskazanym przez użytkownika.

## Zmiany w kodzie (gałąź `legion-go`)

- `LARP_FSR_VERSION` = `auto` | `4` | `3.1` | `2`: wybór dostawcy FSR (`ffxOverrideVersion`) zamiast zawsze najnowszego. Wersja niedostępna na urządzeniu → ostrzeżenie w logu i wybór runtime'u (bez cichej zmiany na coś innego niż „auto”). Testy: `crates/larp-gpu/src/ffx.rs` (`pick_version_tests`).

## Ustawienia zalecane (wstępne, *nie zmierzone w grze*)

- Profil konsoli: `series-s`. Gra sama ogranicza budżety strumieniowania do poziomu Series S.
- Limit klatek: `frame_rate = 30` (ustawienie gry, steruje jej zegarem i interwałem klatki).
- Upscaler: `fsr`, `LARP_FSR_VERSION=3.1`, wyjście 1280×720, tryb Quality (render 853×480) jako punkt startowy.
- NVIDIA DLSS / Streamline / MFG-Unlocker / Reflex: nie instalować na Legion Go.

## Pomiary w grze — *nie zmierzone*

Do zrobienia: średni FPS, 1% low, frametime, VRAM/RAM dla 720p/30 i 1080p/30, przed i po zmianach.

## Znane problemy i ryzyka

- 3 GB UMA to mało dla profilu Series S (budżet VRAM konsoli to ok. 7 GB łącznie z CPU). Prawdopodobnie trzeba będzie podnieść UMA w BIOS/Legion Space albo mocno ograniczyć tekstury. *Do sprawdzenia.*
- Pod stałym obciążeniem GPU traci ok. 35% zegara. Wyniki z krótkich testów są zawyżone.
- README VODKA: GPU bez wsparcia shaderów szkła samochodowego (iGPU 780M nie jest na liście RX 7000) pomija je, więc szyby mogą być ciemne lub migać.

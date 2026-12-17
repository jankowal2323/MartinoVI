# MartinoVI na Lenovo Legion Go (Ryzen Z1 Extreme)

Stan: **wersja robocza** na gałęzi `legion-go`. Sekcje oznaczone *nie zmierzone* czekają na pomiary w grze.

## Sprzęt testowy

| | |
|---|---|
| Urządzenie | Lenovo Legion Go (83E1) |
| CPU / GPU | Ryzen Z1 Extreme, 8C/16T Zen 4; Radeon 780M-class iGPU (RDNA 3, 12 CU), PCI `1002:15BF` |
| Pamięć | 16 GB LPDDR5X, z czego 3 GB zarezerwowane jako UMA „VRAM” (Windows widzi 12,7 GB) |
| Sterownik | AMD 32.0.23044.19 |
| System | Windows 11 (build 26300) |
| Gra | plik wykonywalny Series X/S w wersji 1.0.2.1 (wspierana przez MartinoVI), profil konsoli `series-s` |

## Upscaling: FSR 4 vs FSR 3.1 vs FSR 2 (zmierzone)

### Co jest w paczce `FSR 4.zip`

| Plik | Wersja | Podpis | SHA-256 |
|---|---|---|---|
| `amd_fidelityfx_upscaler_dx12.dll` | 4.0.2.0 | **brak podpisu** | `9123F83739E7BB39…` (pełny w `tools/ffxbench/SHA256SUMS-fsr4.txt`) |
| `amd_fidelityfx_framegeneration_dx12.dll` | 3.1.5.45326 | brak podpisu | `A6F0021A1C8F3F51…` |
| `amd_fidelityfx_dx12.dll` (loader) | 1.0.2.45326 | brak podpisu | `6BF0D4F89611FF3C…` |
| `OptiScaler.dll` + XeSS + D3D12Core | OptiScaler 0.7.9 | OptiScaler brak, XeSS/D3D12Core podpisane | — |

Upscaler 4.0.2 to **nieoficjalny build ścieżki INT8** (modele `fsr4_model_v07_i8_pass1…12`), skompilowany przez osobę trzecią z kodu `FidelityFX-SDK_WithFSR4`. Nie da się go porównać z sumą kontrolną AMD. MartinoVI go **nie dołącza** i nie pobiera; użytkownik może wskazać własny plik.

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

- `LARP_FSR_VERSION` = `auto` | `4` | `3.1` | `2`: wybór dostawcy FSR (`ffxOverrideVersion`) zamiast zawsze najnowszego. Wersja niedostępna na urządzeniu daje ostrzeżenie w logu i wybór runtime'u. Testy: `crates/larp-gpu/src/ffx.rs` (`pick_version_tests`).
- `LARP_FRAMETIME_LOG=<plik.csv>`: jedna linia na klatkę (czas, interwał), raz na sekundę pamięć karty i systemu. `scripts/frametime_stats.py` liczy z niej średni FPS, 1%/0,1% low, percentyle i przycięcia.
- `prepare-shaders --prepare-mode played`: kompiluje poza grą dokładnie te pipeline'y, które gra rysowała we wcześniejszych sesjach (plus wszystkie compute), tą samą ścieżką co start gry, i zapisuje je do cache, z którego gra je wczytuje. Tryby `balanced`/`full` rozgrzewały tylko cache sterownika, z którego gra na 780M nie korzystała.
- `LARP_PIPELINE_MEMORY_GATE=commit`: liczba wątków kompilacji zależy tylko od zapasu commit (RAM + plik stronicowania), jak w larp-amd, a nie od wolnego fizycznego RAM.
- `scripts/legion-go-run.ps1`: profil 720p/30 i 1080p/30, FSR do wyboru, kompilacja na żądanie, 8 wątków kompilacji, przełączniki `-NoRayTracing`, `-Dred`, `-CardBudget`, `-StreamBudget`, `-DrawScale`, `-CrowdDensity`, `-TrafficDensity`, `-Overlay`.
- Menu F10 i launcher: opcja **FSR version** (auto / 4 / 3.1 / 2). Działa od następnego uruchomienia gry (patrz przebieg C niżej).
- Na zintegrowanym GPU zmiana upscalera i jego trybu w F10 też czeka na następny start: przełączanie na żywo przebudowuje bufory gry i kończyło się brakiem pamięci.
- Tylko handheldy: menu F10 i launcher nie pokazują DLSS, Reflex, Frame Warp, DLSS 5 ani MFG. Kod NVIDIA zostaje w środku nieużywany, żeby dało się przenosić poprawki z vodka i larp-amd.
- Fioletowy motyw launchera, menu F10 i panelu F9 (domyślny). Presety launchera: Handheld 720p/30, Handheld 1080p/30, Oszczędzanie baterii 720p/30.

## Ustawienia zalecane (na podstawie pomiarów)

- Profil konsoli `series-s`, limit 30 FPS, wyjście 1280×720, FSR 3.1 Quality (render 848×480).
- `LARP_LAZY_PIPELINES=1`, `LARP_PIPELINE_MEMORY_GATE=commit`, `LARP_PIPELINE_WORKERS=8` (ustawia je skrypt).
- Po każdej dłuższej sesji: `martinovi.exe prepare-shaders --prepare-mode played` (1–2 min), żeby nowe miejsca nie kompilowały się w grze.
- Ray tracing **włączony**: bez niego oświetlenie i cutscenki są czarne.
- **Nie** ustawiać `--card-budget` poniżej budżetu systemu (patrz przebieg 8).
- Na czas gry zamknąć inne programy (Spotify, animowana tapeta, przeglądarka). Każde kilkaset MB RAM ma znaczenie.
- NVIDIA DLSS / Streamline / MFG-Unlocker / Reflex: nie instalować.

## Pomiary w grze (Legion Go, 720p/30, FSR 3.1 Quality, zasilacz podłączony)

Czas startu gry (pipeline'y przy starcie):

| Wariant | Start |
|---|---|
| pełne odtwarzanie listy (83 489 pipeline'ów) | ponad 2 h, 1 wątek, ok. 50/min |
| kompilacja na żądanie, bez pre-cache `played` | 5 002 pipeline'ów, 1 wątek, ok. 21/min |
| na żądanie + `played` + bramka commit | **14 s** (2 746 wczytanych z dysku, 5 skompilowanych) |

Otwarty świat (statystyki od 60. s; RAM systemu 12,7 GB, budżet D3D12 na UMA 8,3–8,7 GB):

| Przebieg | Średni FPS | Mediana klatki | p99 | 1% low | Przycięcia >100 ms | „VRAM” (mediana) | Min. wolny RAM |
|---|---|---|---|---|---|---|---|
| 6: RT wyłączony | 15,1 | 59,8 ms | 205 ms | 1,5 | 284 | 7,6 GB | — |
| 7: RT włączony | 16,0 | 33,5 ms | 187 ms | 1,7 | 315 | 7,8 GB | 65 MB |
| 8: RT + tekstury −2, stream 600 MB, card 6,5 GB (jazda do Vice City, inna scena) | 10,1 | 91,8 ms | 297 ms | 2,2 | 768 | 7,8 GB | 56 MB |

Wnioski:

- **30 FPS w otwartym świecie nie jest osiągnięte.** Mediana 33,5 ms w przebiegu 7 pokazuje, że GPU i CPU dają radę przez większość czasu. Średnią do 16 FPS ściągają przycięcia od braku pamięci: wolny RAM spada do kilkudziesięciu MB, plik stronicowania doszedł do 8,9 GB.
- Zmniejszanie tekstur i budżetu strumieniowania prawie nie zmniejsza pamięci (tekstury to ok. 1,6 GB). Większość zajmują stałe pule vodka: AliasPool 1,2 GB, kopie pamięci gry 0,8–1,0 GB, geometria 0,85 GB, ray tracing 0,5–0,8 GB. Do tego dochodzi ok. 17 GB commit procesu (emulowana pamięć konsoli).
- Przebiegu 8 nie da się porównać FPS z przebiegiem 7: gracz jechał do Vice City, cięższej sceny (poza tym FPS jak wcześniej). Pewne są tylko dane o pamięci: tekstury −2 i stream 600 MB nie zmniejszyły „VRAM”, a przy `--card-budget 6500` vodka była nad limitem w 900 z 900 pomiarów i ciągle przenosiła zasoby (9 496 przeniesień). Tego limitu nie ustawiać.
- 1080p/30: nie mierzone w grze. Przy 720p nie ma zapasu pamięci, więc 1080p nie jest realne bez zmian w pamięci.

### Dystans rysowania 70% i FSR 4 (15.12.2026)

Okno 120 s od wejścia do świata (ten sam zapis, stanie i jazda; okna wyznaczone po spadku z 30 FPS menu). Tekstury −1, RT włączony, 720p, Quality (render 848×480). A to wcześniejszy przebieg przeliczony w ten sam sposób, dlatego jego liczby różnią się od tabeli wyżej.

| Przebieg | Ustawienia | Średni FPS | Mediana klatki | p99 | 1% low | Przycięcia >100 ms | Min. wolny RAM |
|---|---|---|---|---|---|---|---|
| A | draw 100%, tłum/ruch 100%, FSR 3.1 | 11,5 | 81,1 ms | 250 ms | 2,6 | 173 | 138 MB |
| B | draw 70%, tłum/ruch 75%, FSR 3.1 | **13,7** | **69,1 ms** | **159 ms** | **3,9** | **89** | 23 MB |
| D | draw 70%, tłum/ruch 75%, **FSR 4.0.2** | 12,1 | 77,4 ms | 214 ms | 2,8 | 145 | 15 MB |

- Dystans rysowania 70% z tłumem i ruchem 75%: +19% średniego FPS i o połowę mniej przycięć niż A. Mediana liczby wywołań rysowania spadła z 5 398 do 4 288 na klatkę.
- Po ok. 4 minutach B spadł do 9,2 FPS (1% low 1,1) przy wolnym RAM poniżej 25 MB: pamięć nadal jest główną blokadą.
- FSR 4 kosztuje ok. 12% średniego FPS względem FSR 3.1 przy tych samych ustawieniach, zgodnie z pomiarem w benchmarku (ok. 5 ms wobec 2 ms). Według gracza obraz wygląda o wiele lepiej, a różnicy FPS prawie nie czuć. Przy 720p to rozsądny wybór.
- Przebieg C (przerwany): przełączenie FSR w F10 w trakcie gry, w świecie, skończyło się brakiem pamięci (`alias pool: could not allocate the shared heap`, potem `E_OUTOFMEMORY` nawet dla buforów 256 B) i wyłączeniem gry. W przebiegu B przełączenie w menu głównym poprzedziło kropki w regularnej siatce na całym obrazie. W C bez przełączania kropek nie było, w D też. Dlatego wersja FSR działa teraz od następnego startu.

### Bufory obrazu gry w trybie tiled (16.12.2026)

Gra trzyma swoje bufory obrazu (644 tekstury i bufory) w jednej puli. Na konsoli mieści je w 256 MB stron, bo bufory z różnych etapów klatki dzielą pamięć. Na 780M MartinoVI układał je w trybie „placed” (każdy bufor to jeden ciągły zakres) i potrzebował **1235 MB**. Tryb „tiled” mapuje bufory kawałkami po 64 KB tak, jak gra mapuje swoje strony. Na AMD był wyłączony jako niezmierzony. `LARP_ALIAS_TILED=force` go włącza, a `legion-go-run.ps1` robi to domyślnie (`-NoAliasTiled` wraca do placed).

- W menu: pula **404 MB** zamiast 1235 MB, pamięć karty gry 1,70 GB zamiast 2,53 GB, wolny RAM 1,48 GB zamiast 0,71 GB.
- W świecie, okno 120 s jak wyżej (FSR 4, draw 70%, tłum/ruch 75%):

| Przebieg | Bufory obrazu | Średni FPS | Mediana klatki | p99 | 1% low | Klatki >36,7 ms | Pamięć karty (mediana) |
|---|---|---|---|---|---|---|---|
| D | placed | 12,1 | 77,4 ms | 214 ms | 2,8 | 97% | 8,0 GB |
| F | **tiled** | **14,3** | **73,9 ms** | **172 ms** | **4,1** | **75%** | **7,5 GB** |
| G | tiled + DRED (5 min; DRED kosztuje wydajność) | 12,0 | 81,1 ms | 143 ms | 4,4 | 98% | 7,2 GB |

- **Stabilność niepewna:** F zakończył się zawieszeniem GPU (`DEVICE_REMOVED`) po ok. 3 min w świecie. G z DRED grał 5 min bez zawieszenia, więc raport się nie zapisał. Zawieszenie było już wcześniej bez tiled (przebieg 5). Przy następnym zawieszeniu warto mieć włączone `-Dred`.
- Pozostaje ok. 2 GB pamięci karty spoza pul MartinoVI („named by no pool” w panelu F9). Rośnie z 0,7 GB w menu do 2 GB w świecie razem z liczbą shaderów, więc najpewniej to pamięć sterownika (skompilowane shadery, bufory poleceń), zasoby FSR 4 i bufor ekranu. Nie rozpisane dokładniej.

### Mniejsze porcje pul geometrii i kopii (16.12.2026)

Linia „pools' use” w logu pokazuje, ile pule faktycznie trzymają, a ile zajmują. Z domyślnymi porcjami (geometria po 4 MB, sterty kopii po 16 MB) pula geometrii zajmowała 976–1028 MB na 674–809 MB kawałków, a sterty kopii 448–624 MB na ok. 410 MB kopii. Skrypt i launcher ustawiają teraz domyślnie `LARP_PIECES_CHUNK_KB=1024` i `LARP_COPY_SLAB_MB=4`. W skrypcie `-PiecesChunkKb 0 -CopySlabMb 0` przywraca stare rozmiary.

A/B na tej samej trasie, 70 s jazdy w świecie, tiled, FSR 4, dystans 70%:

| Przebieg | Średni FPS | 1% low | p50 / p99 | Przycięcia >100 ms | Commit (mediana) | VRAM (mediana) |
|---|---|---|---|---|---|---|
| A: porcje 4 MB / sterty 16 MB | 12,52 | 5,0 | 78,1 / 120,3 ms | 18 | 16136 MB | 7127 MB |
| **B: porcje 1 MB / sterty 4 MB** | **12,52** | 4,53 | 78,1 / **101,7 ms** | **9** | **15882 MB** | **7068 MB** |

- FPS bez zmian. Więcej mapowań kafelków (1 MB zamiast 4 MB) nie kosztuje na tym GPU.
- Puste miejsce w puli geometrii spadło z ok. 344 MB do 22–118 MB.
- To po jednym przebiegu każdego wariantu: różnice w 1% low i w przycięciach mieszczą się w szumie.
- Czytanie pamięci gry przez GPU bez kopii (zamiast pul Copies i Geometry) nie działa na tym sterowniku: kafelki zamapowane na stertę z istniejącej pamięci (sekcji albo `VirtualAlloc`) zawieszają GPU (`tools/umaprobe`, testy `tiles`, `tiles-address`).

### Gdzie idzie czas klatki w świecie (16.12.2026, przebieg M)

`LARP_CARD_TIMES=1` (czas GPU według tego, co się wykonało, znaczniki czasu D3D12) i liczniki Windows „GPU Engine” co sekundę. 720p, FSR 4 Quality (render 848×480), RT włączony, dystans 70%, ok. 70 s jazdy.

- Klatka trwa 69–78 ms (12,7–14,6 FPS). **Kolejka graficzna GPU jest zajęta 68–76 ms na klatkę**, a licznik Windows pokazuje 95–98% zajętości silnika 3D. Gra jest ograniczona przez GPU, nie przez procesor ani pamięć.
- Czas rozkłada się na ok. 1500 rodzajów pracy: najcięższa pojedyncza praca (compute, raz na klatkę, prawdopodobnie FSR 4) to 6,7 ms; jedno pełnoekranowe rysowanie 3,2–3,8 ms; budowa struktur RT 1,5–2,4 ms; przerwy między listami i oczekiwanie zgłoszeń ok. 5–7 ms. Reszta to setki małych rysowań i dyspozycji po 0,4–1,5 ms.
- **Do stałych 30 FPS potrzeba ok. 2,2× mniej pracy GPU.** Pojedyncze ustawienie tego nie da: FSR 3.1 zamiast 4 oszczędza ok. 4 ms, niższa rozdzielczość renderu tylko część pracy zależnej od pikseli. 30 FPS w otwartym świecie przy 720p z FSR 4 na Radeonie 780M nie jest osiągalne w obecnym stanie warstwy.

### Oświetlenie ziemi co drugą klatkę (16.12.2026)

Pomiar czasu GPU w kilku przebiegach (`LARP_CARD_TIMES=1`) pokazał trzy programy compute gry (`a53a7977fe762268`, `2fe078146e7045ff`, `5a51983c7d66607b`), których koszt zależy od sceny: w dzień 2–4 ms na klatkę, wieczorem **35–50 ms**, czyli ok. 40% pracy GPU. To one odpowiadają za spadek FPS „im dłużej gram”: w grze zmienia się pora dnia, a nie kończy się pamięć. Ich pominięcie (`LARP_SKIP_PIPELINES`) daje czarną ziemię: liczą jej oświetlenie.

Nowy przełącznik `LARP_HALF_RATE_PIPELINES=<hash>,...` uruchamia wybrane programy co drugą klatkę, a pomiędzy zostaje ich wynik z poprzedniej. Skrypt i launcher ustawiają go domyślnie dla tych trzech programów; `-FullRateLighting` w skrypcie (albo pusta zmienna) przywraca każdą klatkę.

| Ten sam fragment (wieczór, FSR 4 Quality, dystans 70%) | Każda klatka (T) | Co druga klatka (V) |
|---|---|---|
| Trzy programy oświetlenia ziemi | 35–45 ms/klatkę | ok. 25 ms/klatkę |
| Kolejka graficzna GPU | 110–125 ms/klatkę | ok. 95 ms/klatkę |
| FPS w świecie | 7–9 | 10–12 |

Gracz nie widział migania ani smużenia ziemi. Hashe dotyczą wersji 1.0.2.1 gry.

**Aktualizacja 17.12.2026: jedna klatka na trzy.** Skrypt (`-LightingRate 3`) i launcher (`<hash>:3`) liczą teraz te trzy programy w jednej klatce na trzy. Przebieg Z (wieczór, te same ustawienia): `a53a7977fe762268` ok. 11 ms na klatkę zamiast ok. 22, kolejka graficzna GPU ok. 66 ms zamiast ok. 97, FPS w świecie 10–14 (wcześniej 8–12). Gracz nie widział neonów, smużenia ani skoków jasności ziemi. `-LightingRate 2` przywraca co drugą klatkę.

Odrzucone: kolejne programy co drugą klatkę (`39f0e9aeb156a61c`, `b80cd30e37e3fa05`, `ba8d7e9186d13c60`, `915ed81ea580a276`, `b58eb3ca6ee46427`) dają czerwono świecące krzaki i trawę („neony”), wspólnym winowajcą obu prób był `39f0e9aeb156a61c`. Ograniczenie pętli świateł w programach oświetlenia ziemi do 2 z 8 słów maski nie zmieniło ich kosztu (przebieg Y).

**Bezpieczna szybka matematyka w shaderach na AMD (17.12.2026).** Przeniesione z VGLALALA/vodka-rdna (v1.4.0, commit 72a4ee1): na kartach AMD poza RX 9000 tłumacz włącza szybką matematykę zmiennoprzecinkową bez flag `nnan`/`ninf` (`0x19`), które na RX 6000/7000 dawały czarne plamy w cieniu. `LARP_AMD_FAST_FP=0` wyłącza ją całkiem, `=1` daje pełną. Porównanie z tego samego zapisu (noc, na stojąco, 35 s):

| Na klatkę | Bez (AMD_FAST_FP=0) | Bezpieczna szybka |
|---|---|---|
| `a53a7977fe762268` | 20,4 ms | 18,5 ms |
| `2fe078146e7045ff` | 10,0 ms | 9,3 ms |
| kolejka graficzna GPU | 112 ms | 107 ms |

Zysk ok. 5%; czarnych plam gracz nie widział. Zmiana tłumacza oznacza jednorazową pełną kompilację shaderów (3–7 min).

Inne sprawdzone w tej sesji, bez zysku FPS: `LARP_SUBMIT_AHEAD=1`, sterty kart 32 MB z zapasem tekstur 128 MB (−0,3 GB pamięci GPU), czyszczenie pul poleceń, tryb mocy 30 W (+ok. 2 FPS, przegrzewanie), generacja klatek (odrzucona przez gracza z powodu opóźnienia). Dane tekstur gry nie są zdublowane w RAM: Windows już je oddaje.

### Podsumowanie prób z 17.12.2026: gdzie jest granica

Stałych 30 FPS w 720p z FSR 4 na Radeonie 780M przy ok. 20 W nie udało się osiągnąć. Pomiary czasu GPU (`LARP_CARD_TIMES=1`), noc w grze:

| Wariant | FPS w świecie | Obraz |
|---|---|---|
| domyślny (FSR 4 Quality, dystans 70%, światło 1/3, szybka matematyka) | ok. 9–10 (wieczór 10–14) | pełny |
| ray tracing wyłączony (`-NoRayTracing`), FSR 4 Performance, dystans 35–50%, opcje gry „low” | 18–22 | brak światła odbitego: ciemne wnętrza, mleczna mgła |
| RT włączony, opcje „low”, światło 1/8, dystans 35% | ok. 15–17 | usterki światła |
| RT włączony, FSR 4 Ultra Performance (432×240), dystans 20% | ok. 16 | jak PS2, niegrywalne |
| profil „zbalansowany” (RT, ustawienia domyślne, FSR 4 Performance, 50%) | ok. 9–10 | pełny |

Wnioski:
- Najdroższe programy (`a53a7977fe762268`, `2fe078146e7045ff`, `5a51983c7d66607b`, `b80cd30e37e3fa05`, `ba8d7e9186d13c60`) znikają całkiem przy `LARP_RT=off`: liczą oświetlenie odbite (GI) w punktach trafień promieni. Ich koszt nie zależy od rozdzielczości renderu, tylko od sceny i pory dnia (w nocy więcej świateł).
- Ograniczenie pętli świateł tych programów, async compute gry (`-RecordingThreads 5`) i opcje jakości gry na „low” nie zmieniły ich kosztu istotnie.
- Złożenie głębi ostrości (`456f02b52910aabc`, ok. 4–5 ms) wykonuje się także przy `depth_of_field = off`; przy wyłączonej głębi ostrości można je pominąć bez zmiany obrazu (`LARP_SKIP_PIPELINES=456f02b52910aabc`).
- Wyniki innych osób na Z1 Extreme / 780M (doniesienia prasowe, 12.2026): 14–22 FPS bez generowania klatek, także przy 30 W; ok. 40 FPS tylko z generowaniem klatek.

## Znane problemy i ryzyka

- **Pamięć to główna blokada.** Na APU GPU i CPU dzielą jeden RAM, a vodka trzyma osobne kopie pamięci gry dla GPU (pula Copies, sterta gry). Realna poprawa wymaga, żeby GPU czytało pamięć gry bezpośrednio (D3D12 na UMA na to pozwala). To duża zmiana w warstwie GPU.
- Rezerwacja „3 GB VRAM” w BIOS nie ogranicza D3D12: budżet na UMA wynosi ok. 8,7 GB i obejmuje współdzielony RAM. Zwiększenie rezerwacji odebrałoby RAM Windowsowi.
- Raz (przebieg 5) GPU zawiesiło się (`DEVICE_HUNG`) ok. 23 s po wejściu do świata z RT. W przebiegu 7 (RT + DRED) się nie powtórzyło. Przyczyna nieznana.
- Samochody bywają całe czarne: vodka pomija na tym iGPU shader szyb samochodowych (`LARP_AMD_GLASS_PREPASS`), bo na części kart AMD zawiesza kompilację.
- Pod stałym obciążeniem GPU traci ok. 35% zegara.
- Cache sterownika AMD (`DxcCache`) urósł do 12 GB po pre-cache `full`. Trybu `full` nie używać.
- Dysk z grą (E:, Lexar E300 na USB) kilka razy zniknął na chwilę (`os error 433`, zdarzenie `disk` 51, gra kończy się czarnym ekranem przy wczytywaniu). Plan zasilania wyłączał dyski po 30 s bezczynności. Pomogło ustawienie w bieżącym planie: „Wyłącz dysk twardy po” = Nigdy i wstrzymywanie selektywne USB = Wyłączone (`powercfg`). Po zmianie planu zasilania (np. tryb w Legion Space) trzeba to sprawdzić ponownie.

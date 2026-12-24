# Mapa meničov a smart ekosystémov

Stav k 24. 12. 2026. Len prieskum, nič z toho nie je implementované. Žiadna cesta nebola
skúšaná na skutočnom zariadení; čísla registrov sa tu zámerne neuvádzajú.

**Dáta pre agentov:** [`inverters.csv`](inverters.csv) (156 značiek s cestou a dôkazom),
[`smart-ecosystems.csv`](smart-ecosystems.csv) (50 ekosystémov),
[`inverters-unresolved.csv`](inverters-unresolved.csv) (113 názvov bez doloženej cesty).

## 1. Závery

1. **Nestavať konektor na značku, ale na protokol.** Z 134 značiek s dobrým dôkazom má 85 niektorú
   formu Modbusu alebo SunSpec. Konektor teda stačí jeden pre 63 % z nich; ku každej rodine však treba profil.
2. **Veľa značiek je ten istý menič s iným logom.** Napríklad mapa Deye platí aj pre Sunsynk, Sol-Ark
   a NeoVolta, mapa Solinteg pre Wattsonic, Sunways a M-TEC.
3. **Off-grid je iný svet.** Rozšírené lacné meniče (Axpert a klony) nehovoria Modbusom, ale textovým
   protokolom PI30 cez RS232/USB, alebo idú cez Wi-Fi kolektor EyeBond/SmartESS.
4. **Prepájať treba cez hub, nie každý s každým.** Pri hviezde stačí jeden vstup alebo výstup na
   ekosystém. Výstup do Home Assistantu cez MQTT už hub má.
5. **Spätný smer existuje.** Zariadenia z Home Assistantu sa dajú dostať do aplikácie Tuya a cez
   Matter do Apple, Google, Alexa a SmartThings. eWeLink CUBE prijíma cudzie zariadenia cez
   vlastné lokálne API.
6. **SmartThings vyraď z prvej vlny.** API je od konca roka 2026 platené.

## 2. Ako čítať tabuľky

| Znak | Význam |
|---|---|
| Typ G / H / O | on-grid / hybrid / off-grid |
| Typ M / B / C / R | mikromenič / batéria (AC systém) / komerčný / solárny regulátor |
| Dôkaz **A** | existuje kód alebo dokumentácia, ktorá značku priamo podporuje; odkaz je v CSV |
| Dôkaz **B** | značka je v zozname alebo na fóre, rodina protokolu je odhad |
| Dôkaz **C** | značka je v registri, protokol neoverený |

Typ vychádza z produktových radov značky a certifikačného zoznamu; pri kúpe over konkrétny model.
Port a unit sú predvolené hodnoty z overených šablón, nie záruka pre každý model.

**Úplnosť.** „Všetci výrobcovia“ sa doložiť nedá, preto som zoznam meral voči verejným databázam:

| Zdroj | Pokrytie |
|---|---|
| Certifikačný zoznam CEC (USA) | 63 zo 152 výrobcov, 1807 z 2343 modelov (77 %) |
| Zoznam SolarAssistant (hlavne off-grid a hybrid) | 44 zo 68 značiek |
| Šablóny evcc pre batérie a hybridy (Európa) | všetci výrobcovia meničov a batérií |
| Bez doloženej cesty | 89 výrobcov z CEC (prevažne komerčné systémy a americké značky) a 24 značiek zo SolarAssistant |

Slabé miesto: značky predávané hlavne v Číne, Indii a Latinskej Amerike. Tie databázy pokrývajú
len čiastočne.

## 3. Čo postaviť: konektory podľa počtu značiek

Počítané len zo značiek s dôkazom A (134).

| Poradie | Konektor | Značiek | Nových | Spolu |
|---|---|---|---|---|
| 1 | Modbus + SunSpec s profilmi | 85 | +85 | 85 (63 %) |
| 2 | Lokálne HTTP/JSON s profilmi | 33 | +20 | 105 (78 %) |
| 3 | Solarman V5 (rozšíriť existujúci) | 21 | +5 | 110 (82 %) |
| 4 | PI30 cez RS232/USB | 3 | +2 | 112 (84 %) |
| 5 | EyeBond/SmartESS kolektor | 11 | +4 | 116 (87 %) |
| – | Zvyšok: vlastný cloud alebo vlastný protokol | 18 | | 134 |

- **HTTP nie je jeden protokol.** Každá značka má inú adresu, prihlásenie a JSON. Spoločný môže byť
  len konektor s profilmi.
- **PI30** pridá podľa istých dôkazov málo značiek. Pravdepodobne však otvorí ďalších osem
  (Kodak, WKS, Phocos, OPTI-Solar…), ktoré majú len dôkaz B.
- **SolarAssistant** je skratka: ak ho používateľ má, stačí čítať jeho MQTT.
- **Zvyšok:** Waaree, Danfoss Solar, Envertech, NEP (Northern Electric), Hypontech, Absaar, Renac, Slenergy, Autarco, WEG, Intelbras, Redback, RCT Power, Hanchu ESS, EP Cube (Canadian Solar), Powervault, Bluetti, Siseli („Solar of Things“).

### Zdroje hotových máp registrov

| Projekt | Licencia | Obsah |
|---|---|---|
| [evcc](https://github.com/evcc-io/evcc/tree/master/templates/definition/meter) | MIT | 266 šablón: meniče, batérie, merače vrátane znamienok |
| [ha-solarman](https://github.com/davidrapan/ha-solarman/tree/main/custom_components/solarman/inverter_definitions) | MIT | 30 máp, väčšina s odkazom na PDF výrobcu |
| [mpp-solar](https://github.com/jblance/mpp-solar) | MIT | príkazy PI16, PI17, PI18, PI30, PI41, BMS JK a Daly |
| [homeassistant-solax-modbus](https://github.com/wills106/homeassistant-solax-modbus) | Apache-2.0 | SolaX, Solis, Growatt, Sofar, SRNE, Solinteg, Swatten, AlphaESS, Viessmann |
| [sunsynk](https://github.com/kellerza/sunsynk) | Apache-2.0 | Deye / Sunsynk |
| [solar-inverter-cloud-bridge](https://github.com/jay0x/solar-inverter-cloud-bridge) | MPL-2.0 | EyeBond, SMG, MUST, PI30; podmienky licencie platia na úrovni súborov |
| [OpenDTU](https://github.com/tbnobody/OpenDTU) | GPL-2.0 | len ako zariadenie na druhej strane, kód nepreberať |

## 4. Rodiny: jeden profil, viac značiek

| Rodina | Značky s dôkazom | Pravdepodobné, treba test |
|---|---|---|
| Deye | Deye, Sunsynk, Sol-Ark, NeoVolta, Bosswerk, Kevolt, mikromeniče Anker | – |
| Solinteg | Solinteg, Wattsonic, Sunways STH, M-TEC Energy Butler, SunEnergyBox, A-Tronix AX2 | – |
| FoxESS | FoxESS, Solakon ONE, Tepto, A-Tronix AX Plus, Waaree (cloud) | – |
| SolaX | SolaX, Qcells Q.HOME HYB | Tigo TSI |
| Sofar | Sofar, ZCS Azzurro | – |
| SAJ | SAJ, Ampere StoragePro | – |
| Solis | Solis, Axitec AXIhycon | – |
| Senergy | Senergy, SolarMax SP, Strong Energy | – |
| AISWEI | Solplanet, Zeversolar, KACO NH3 (dongle) | – |
| TSUN | TSUN, Sunology | – |
| Voltronic PI30 | Voltronic, MPP Solar, Mecer, časť PowMr | Kodak, WKS, Phocos, OPTI-Solar, RCT (ZA), Effekta, Synerji, The Sun Pays |
| SMG (EyeBond) | Anenji, Sandisolar, Sumry, EASUN SMG II | Vevor 3500 W, Powland |
| SRNE | SRNE, časť PowMr | časť EG4, EASUN, Sun Gold Power |

**Pozor na tri pasce:**

- PowMr a EASUN predávajú pod jednou značkou meniče s rôznymi protokolmi. Značka nestačí, treba
  model a test čítaním.
- „RCT“ sú dve firmy: nemecká RCT Power a juhoafrické RCT s meničmi typu Axpert.
- Rovnaký názov modelu môže mať podľa firmvéru inú mapu. Profil preto musí najprv prečítať
  identifikáciu a pri nezhode nič nehlásiť.

## 5. Meniče: hybridné a on-grid (91)

| Značka | Typ | Rodina | Lokálna cesta | Port / unit | Cloud | Dôkaz | Poznámka |
|---|---|---|---|---|---|---|---|
| A-Tronix | H | FoxESS / Solinteg | Modbus TCP, Modbus RTU | unit 247 / 255 | – | A | AX Plus = FoxESS, AX2 GEN3 = Solinteg. |
| ABB / FIMER / Power-One | G H C | FIMER | lokálne HTTP, SunSpec, Modbus RTU, Modbus TCP | – | Aurora Vision (neoverené) | A | VSN300/VSN700 REST; staré PVI RS485. |
| Afore | G H | Afore | Modbus RTU, Solarman V5 | unit 1 | – | A | RS485 treba prepnúť na „Modbus“. |
| AlphaESS | H B | AlphaESS | Modbus TCP, Modbus RTU | 502; unit 85 | AlphaESS OpenAPI | A |  |
| Amensolar | H | neznáma | neznáme | – | – | B |  |
| Ampere (EKD) | H | SAJ | Modbus TCP, Modbus RTU | unit 1 | – | A | StoragePro = SAJ H2/HS2. |
| Anker SOLIX | B H | Anker | Modbus TCP | 502; unit 1 | komunitné | A | Oficiálna integrácia aj dokumentácia Modbus. |
| Autarco | G H | Autarco | len cloud | – | Autarco API | A |  |
| Axitec | H B | Solis | Modbus RTU | unit 1 | – | A | AXIhycon 12-15H. |
| batterX | H | batterX | lokálne HTTP | – | – | A |  |
| Bluesun | H | Afore / Hopewind | Solarman V5, EyeBond/SmartESS | – | SmartESS | A | Dva rôzne základy podľa modelu. |
| Bosch BPT-S | H | Bosch | lokálne HTTP | – | – | A |  |
| CHINT / CPS | G H C | CHINT | Modbus RTU, Solarman V5 | unit 1 | – | A |  |
| Danfoss Solar | G | Danfoss | vlastný RS485 | – | – | A | ComLynx cez RS485. |
| Delta Electronics | G H C | Delta | neznáme | – | MyDeltaSolar (neoverené) | C | Protokol v tejto rešerši neoverený. |
| Deye | G H M B | Deye | Solarman V5, Modbus RTU, Modbus TCP, Bluetooth | 8899 (V5); unit 1 | DeyeCloud (už v hube) | A | Už v hube, ale len mapa SG05LP3. Doplniť mapy hybrid 1F, string, mikro. |
| Duracell Energy | H B | neznáma | neznáme | – | – | B |  |
| Dyness | H B | neznáma | neznáme | – | – | B |  |
| E3/DC | H B | E3DC | Modbus TCP, vlastný TCP, MQTT | unit 1 | – | A | Vlastný protokol je RSCP (lokálny). |
| EcoFlow | B H M | EcoFlow | Modbus TCP, MQTT, Bluetooth | 502; unit 1 (PowerOcean) | Developer API | A | PowerOcean Modbus zapína inštalatér. |
| Enpal | H B | Enpal | lokálne HTTP | – | – | A | Lokálny InfluxDB 2. |
| EP Cube (Canadian Solar) | H B | EP Cube | len cloud | – | EP Cube cloud | A |  |
| FENECON / OpenEMS | H B C | OpenEMS | Modbus TCP, lokálne HTTP | – | FEMS | A |  |
| Ferroamp | H C | Ferroamp | Modbus TCP | 502; unit 1 | – | A | Modbus zapína inštalatér. |
| Fortress Power | H B | neznáma | neznáme | – | – | B |  |
| FoxESS | G H B | FoxESS | Modbus RTU, Modbus TCP | unit 247 (H1/H3), 1 (Avocado) | FoxESS OpenAPI | A |  |
| Fronius | G H | Fronius | lokálne HTTP, Modbus TCP, SunSpec | HTTP; 502, merač unit 200 | Solar.web | A | GEN24: Solar API treba zapnúť. |
| Generac (PWRcell) | H B | Generac (?) | SunSpec | – | MobileLink (súkromné) | B | Integrácia pokrýva MobileLink; PWRcell neoverený. |
| Ginlong Solis | G H O | Solis | Modbus RTU, Modbus TCP, Solarman V5 | unit 1; 9600 Bd | SolisCloud API | A | API pre koncových používateľov sa zapína cez podporu. |
| GivEnergy | H B | GivEnergy | Modbus TCP, MQTT | – | GivEnergy Cloud | A |  |
| GoodWe | G H B | GoodWe | UDP, Modbus RTU, Modbus TCP | UDP 8899; unit 247 | SEMS (komunitné) | A | Časté čítanie môže rušiť SEMS. |
| Growatt | G H O M B | Growatt | Modbus RTU, Modbus TCP, MQTT | unit 1; proxy TCP 5279 | Growatt OpenAPI (token) | A | Off-grid SPF má vlastnú mapu. |
| Hanchu ESS | H B | Hanchu | len cloud | – | Hanchu Cloud | A |  |
| Hinen | H B | Hinen | Solarman V5, Modbus RTU | – | Hinen OpenAPI | A |  |
| Hoymiles | M H B | Hoymiles | Modbus TCP, lokálne HTTP, MQTT, vlastný TCP | DTU-Pro-S, unit 1 | S-Miles (komunitné) | A | OpenDTU/AhoyDTU nahrádza originálny DTU. Micro Storage má MQTT od výrobcu. |
| Huawei | G H B C | Huawei | Modbus TCP, Modbus RTU | 502 / 6607; unit 1 | Northbound API | A | Modbus zapína inštalatér. |
| Hypontech | G M H | Hypontech | len cloud | – | Hypontech Cloud | A |  |
| HYXiPower | M H B | HYXi | Modbus TCP | – | HYXi OpenAPI | A |  |
| IBC Solar | H | IBC | Modbus TCP, Modbus RTU | 502; unit 3 | – | A |  |
| Imeon | H | Imeon | lokálne HTTP | – | – | A |  |
| Ingeteam | G H C | Ingeteam | neznáme | – | – | C | Protokol v tejto rešerši neoverený. |
| Intelbras | G M | Intelbras | len cloud | – | Solar Plus | A |  |
| INVT | G H | INVT | Solarman V5, Modbus RTU | – | – | A |  |
| KACO | G H C | KACO | Modbus TCP, SunSpec, Modbus RTU | 502; unit 3 (NH3) | – | A |  |
| Kevolt | H | Deye | EyeBond/SmartESS | – | SmartESS (neoverené) | A | Trojfázová mapa kompatibilná s Deye. |
| Kostal | G H | Kostal | Modbus TCP, SunSpec, lokálne HTTP | 1502; unit 71 | Solar Portal (komunitné) | A | Len jeden Modbus klient. |
| KSTAR | H | KSTAR | Solarman V5, Modbus RTU | – | – | A | Dokument dodal výrobca projektu. |
| LG Electronics ESS | H B | LG | lokálne HTTP | – | – | A |  |
| Livoltek | H G | Livoltek | neznáme | – | – | B |  |
| M-TEC | H B | Solinteg | Modbus RTU, Modbus TCP, MQTT | unit 247 / 255 | – | A | Energy Butler. |
| MAXGE / Retelec | G | MAXGE | Solarman V5 | – | – | A |  |
| Megarevo | H | Megarevo | Solarman V5, Modbus RTU | – | Solarman | A |  |
| NeoVolta | H | Deye | Modbus RTU | – | – | A | Uvedené v rodine Deye. |
| Omnik / Trannergy | G | Omnik | vlastný TCP, lokálne HTTP | 8899 | Solarman | A |  |
| Qcells | H G | SolaX | Modbus TCP, Modbus RTU, lokálne HTTP | unit 1 | QcellsCloud | A | Q.HOME HYB-G3/G4 = SolaX. Iné rady Qcells môžu mať iný základ. |
| RCT Power | H B | RCT | vlastný TCP | TCP 8899 (neoverené) | – | A | Nezamieňať s juhoafrickým RCT (Voltronic). |
| Redback | H | Redback | len cloud | – | Redback API | A |  |
| Renac | G H | Renac | len cloud | – | Renac portál | A |  |
| Renon Power | H | Renon | Solarman V5 | – | – | A |  |
| SAJ | G H B | SAJ | Modbus TCP, Modbus RTU, lokálne HTTP | unit 1 | Elekeeper/eSolar (súkromné API) | A | V CEC ako Guangzhou Sanjing. |
| Schüco (SGI) | G | KACO | lokálne HTTP | – | – | A | SGI-9k podľa projektu KACO. |
| SENEC | H B | SENEC | lokálne HTTP | – | mein-senec / Connect | A | P4 lokálne nepodporuje evcc. |
| Senergy | G H | Senergy | Modbus TCP, Modbus RTU | unit 1 | – | A |  |
| Sermatec | H | Sermatec | Modbus RTU | unit 1 | – | A |  |
| Sigenergy | H B | Sigenergy | Modbus TCP | 502; unit 247 | mySigen | A | Modbus zapína inštalatér. |
| Sinexcel | C H | Sinexcel | Modbus TCP | – | – | A | Batériový menič; OpenEMS modul. |
| Slenergy | G H | Slenergy | len cloud | – | SmartM | A |  |
| SMA | G H B C O | SMA | Modbus TCP, SunSpec, lokálne HTTP, UDP | 502; unit 3 | SMA API (zmluva) | A | Sunny Island = off-grid. Speedwire je multicast. |
| SofarSolar | G H B | Sofar | Modbus RTU, Modbus TCP, Solarman V5 | 8899 / 502; unit 1 | SofarCloud (komunitné) | A |  |
| Sol-Ark | H | Deye | Modbus RTU | – | PowerView/MySolArk (neoverené) | A | Rovnaká rodina ako Deye/Sunsynk. |
| SolarEdge | G H B | SolarEdge | SunSpec, Modbus TCP | 1502; unit 1 | Monitoring API (300/deň) | A | Len jeden Modbus klient. |
| SolarMax | G B | Senergy / vlastné | Modbus TCP, vlastný TCP | unit 1 | MaxWeb (neoverené) | A | SP = Senergy; staršie MaxComm TCP. |
| Solarwatt | H B | Solarwatt | lokálne HTTP | – | KiwiGrid | A |  |
| SolaX Power | G H B | SolaX | Modbus TCP, Modbus RTU, lokálne HTTP | 502; RS485 19200 Bd; unit 1 | SolaX Cloud (token) | A |  |
| Solinteg | H | Solinteg | Modbus RTU, Modbus TCP | unit 247 (G2), 255 (G3) | – | A |  |
| Solplanet / AISWEI | G H | AISWEI | lokálne HTTP, Modbus TCP | 502; unit 1; HTTP dongle | Solplanet cloud (neoverené) | A | KACO NH3 používa AISWEI dongle. |
| Steca | G | Kostal | lokálne HTTP | – | – | A | Rovnaká šablóna ako Piko MP plus. |
| Strong Energy | H | Senergy | Modbus RTU | unit 1 | – | A |  |
| SunEnergyBox | H | Solinteg | Modbus RTU, Modbus TCP | unit 255 | – | A |  |
| Sungrow | G H B C | Sungrow | Modbus TCP, Modbus RTU, lokálne HTTP | 502; unit 1 | iSolarCloud OpenAPI | A | SG5K-D s WiFi V31 šifruje Modbus. |
| SunPower (PVS) | G M B | SunPower | lokálne HTTP | – | – | A |  |
| Sunsynk | H G | Deye | Modbus RTU, Modbus TCP | unit 1 | Sunsynk Connect | A | Mapa Deye. |
| Sunways | H | Solinteg | Modbus RTU, Modbus TCP | unit 255 | – | A | STH GEN3. |
| Swatten | H | Swatten | Modbus RTU, Solarman V5 | – | – | A |  |
| Tigo Energy | H | SolaX | Modbus TCP, Modbus RTU | – | – | B | Tigo TSI je v zozname SolaX Gen4. |
| Viessmann (Vitocharge, HINV) | H B | Viessmann | Modbus TCP, Modbus RTU | – | ViCare (oficiálne API) | A |  |
| Waaree | G H | FoxESS | len cloud | – | FoxESS OpenAPI (rebrand portálu) | A |  |
| Wattsonic | H | Solinteg | Modbus RTU, Modbus TCP | unit 247 / 255 | – | A |  |
| WEG | G H C | WEG | len cloud | – | WEG Solar Portal API | A |  |
| ZCS Azzurro | G H | Sofar | Modbus RTU, Modbus TCP, Solarman V5 | unit 1 | – | A | Rebrand Sofar. |
| Zeversolar | G | AISWEI | lokálne HTTP | – | – | A |  |

## 6. Meniče: off-grid a regulátory (32)

Off-grid rady majú aj Growatt (SPF), Solis, SMA (Sunny Island) a Bluetti; sú v ostatných tabuľkách.

| Značka | Typ | Rodina | Lokálna cesta | Port / unit | Cloud | Dôkaz | Poznámka |
|---|---|---|---|---|---|---|---|
| Anenji | O H | SMG | EyeBond/SmartESS, Modbus RTU, Solarman V5 | – | SmartESS | A |  |
| EASUN Power | O H | SMG / SRNE / PI30 | Modbus RTU, EyeBond/SmartESS, PI30 (RS232/USB) | – | SmartESS | B | Rodina podľa modelu. |
| Effekta | O H | Voltronic PI30 (?) | PI30 (RS232/USB) | – | – | B |  |
| EG4 Electronics | H O | LuxPower / SRNE | Modbus RTU, vlastný TCP | – | EG4 (komunitné) | A | Rodina podľa modelu. |
| EPEVER | R O | EPEVER | Modbus RTU, Bluetooth | – | – | A |  |
| Felicity Solar | O H B | Felicity | Modbus RTU, vlastný TCP | – | Felicity OpenAPI | A |  |
| Kodak Solar | O H | Voltronic PI30 (?) | PI30 (RS232/USB) | – | – | B | Rodina odhadnutá, treba test. |
| LuxPower | H O | LuxPower | vlastný TCP, Modbus TCP, Modbus RTU, MQTT | – | Lux portál (komunitné) | A |  |
| LVYUAN | O | JsdSolar | EyeBond/SmartESS | – | SmartESS | A |  |
| Mecer | O H | Voltronic PI30 | PI30 (RS232/USB) | 2400 Bd | – | B |  |
| MidNite Solar | H O R | MidNite | neznáme | – | – | B | Protokol v tejto rešerši neoverený. |
| Morningstar | O R | Morningstar | Modbus RTU, Modbus TCP | 502 | – | A | Verejná špecifikácia registrov. |
| MPP Solar | O H | Voltronic PI30 | PI30 (RS232/USB), EyeBond/SmartESS | 2400 Bd | SmartESS | A |  |
| MUST Power | O H | MUST | Modbus RTU, Modbus TCP, EyeBond/SmartESS | – | SmartESS | A |  |
| OPTI-Solar | O H | Voltronic PI30 (?) | PI30 (RS232/USB) | – | – | B |  |
| OutBack Power | O H R | OutBack | SunSpec, Modbus TCP | – | OPTICS RE | A | Cez AXS Port alebo MATE3s. |
| Phocos Any-Grid | O H | Voltronic PI30 (?) | PI30 (RS232/USB) | – | – | B |  |
| PowMr | O H R | SRNE / PI30 / SMG | Modbus RTU, PI30 (RS232/USB), EyeBond/SmartESS | – | SmartESS | A | Podľa modelu tri rôzne protokoly. |
| RCT (ZA) | O H | Voltronic PI30 (?) | PI30 (RS232/USB) | – | – | B | Model RCT-AXMK4 v SolarAssistant. |
| Renogy | R O B | Renogy | Bluetooth, Modbus RTU | – | Renogy cloud | A | BT-1/BT-2. |
| Sandisolar | O H | SMG / Aohai | EyeBond/SmartESS, Bluetooth | – | SmartESS | A |  |
| Schneider Conext / Xantrex | O H R G | Schneider | SunSpec, Modbus TCP | 502 (neoverené) | Insight | B | Cez ComBox/Insight. |
| Siseli („Solar of Things“) | O H | Siseli (platforma) | len cloud | – | Solar of Things | A | Cloudová platforma viacerých off-grid značiek. |
| SRNE | O H R | SRNE | Modbus RTU, Solarman V5, EyeBond/SmartESS | unit 1 | SmartESS / Solar of Things | A |  |
| Studer Innotec | O H R | Studer | Modbus RTU | – | – | A | Xtender, VarioTrack, VarioString. |
| Sumry | O H | SMG | EyeBond/SmartESS | – | SmartESS | A |  |
| Sun Gold Power | O H | SRNE (?) | neznáme | – | – | B | Rodina odhadnutá, treba test. |
| Synerji | O | Voltronic PI30 (?) | PI30 (RS232/USB) | – | – | B |  |
| The Sun Pays | O | Voltronic PI30 (?) | PI30 (RS232/USB) | – | – | B | Existujú aj klony. |
| Victron Energy | O H B R | Victron | MQTT, Modbus TCP, Bluetooth, vlastný RS485 | MQTT 8883/1883; 502, unit 100 | VRM API | A | Najlepšie otvorený off-grid systém. |
| Voltronic Power (Axpert, InfiniSolar) | O H | Voltronic PI30 | PI30 (RS232/USB), EyeBond/SmartESS | RS232 / USB HID, 2400 Bd | SmartESS / WatchPower | A | Textové príkazy, nie Modbus. Varianty PI16, 17, 18, 30, 41. |
| WKS | O H | Voltronic PI30 (?) | PI30 (RS232/USB) | – | – | B | EVO Circle. |

## 7. Mikromeniče (11)

| Značka | Typ | Rodina | Lokálna cesta | Port / unit | Cloud | Dôkaz | Poznámka |
|---|---|---|---|---|---|---|---|
| Absaar | M | Absaar | vlastný TCP | – | mini-ems.com | A |  |
| APsystems | M B | APsystems | lokálne HTTP, SunSpec, Modbus TCP | ECU 502/1502 | EMA (neoverené) | A | V CEC ako Altenergy. |
| Astro-Energy | M | Astro-Energy | Solarman V5, Modbus RTU | – | – | A |  |
| Atmoce | M B | Atmoce | Modbus TCP | 502; unit 1 | portál | A |  |
| Bosswerk | M | Deye | Modbus TCP, Solarman V5 | unit 1 | Solarman | A | Mikromenič Deye. |
| Enphase | M B | Enphase | lokálne HTTP, Modbus TCP | HTTPS + token | Enlighten v4 (1000/mes.) | A |  |
| Envertech | M | Envertech | vlastný TCP | TCP 14889 | EnverPortal | A |  |
| NEP (Northern Electric) | M | NEP | len cloud | – | NEPViewer (komunitné) | A |  |
| Sunology | M B | TSUN | Solarman V5, vlastný TCP | 8899 | – | A | PLAY2/GO. |
| TSUN | M | TSUN | Solarman V5, vlastný TCP | 8899 | TSUN/Talent (neoverené) | A |  |
| Zendure | B M | Zendure | lokálne HTTP, MQTT | – | Zendure cloud | A | Lokálne API sa zapína v appke. |

## 8. Batériové a AC systémy (22)

| Značka | Typ | Rodina | Lokálna cesta | Port / unit | Cloud | Dôkaz | Poznámka |
|---|---|---|---|---|---|---|---|
| Ads-tec | B C | Ads-tec | Modbus TCP | unit 2 | – | A |  |
| Bluetti | B O | Bluetti | Bluetooth | – | komunitné | A | V CEC ako Poweroak. |
| BYD | B C | BYD | vlastný TCP, Modbus TCP | – | – | A | Batérie HVS/HVM/LVS, nie menič. |
| FranklinWH | B | FranklinWH | Modbus TCP | – | FranklinWH cloud | A |  |
| Homevolt (Tibber) | B | Homevolt | lokálne HTTP | – | – | A | API aktivuje podpora Tibber. |
| Indevolt | B | Indevolt | lokálne HTTP | 8080 | – | A |  |
| INTILION | B C | INTILION | Modbus TCP | 502; unit 1 | – | A |  |
| Marstek | B | Marstek | UDP, Modbus TCP, Modbus RTU, Bluetooth | UDP 30000; 502 | – | A | Integráciu publikuje výrobca. |
| MaxxiCharge | B | MaxxiCharge | lokálne HTTP | – | CCU | A |  |
| Powervault | B | Powervault | len cloud | – | Powervault API | A |  |
| Pylontech Force | B | Pylontech | Solarman V5, Modbus RTU, vlastný RS485 | – | – | A |  |
| REFU | C | REFU | Modbus TCP | – | – | A | Batériový menič; OpenEMS modul. |
| Roche Energy | B C | Roche | Modbus TCP | – | – | A |  |
| SAX Power | B | SAX | Modbus TCP | 502; unit 64 | – | A |  |
| Sessy | B | Sessy | lokálne HTTP | – | – | A |  |
| Siemens Junelight | B | Siemens | Modbus TCP | unit 1 | – | A |  |
| Solakon | B | FoxESS | Modbus TCP | 502; unit 1 | – | A | Integráciu publikuje výrobca. |
| sonnen | B | sonnen | lokálne HTTP | 8080 | – | A | Token len na riadenie. |
| SunEnergyXT | B | SunEnergyXT | lokálne HTTP | – | – | A |  |
| Tepto | B | FoxESS | Modbus TCP, Modbus RTU | unit 1 | – | A |  |
| Tesla Powerwall | B | Tesla | lokálne HTTP | – | Fleet API (platené) | A | Powerwall 3 lokálne obmedzený. |
| VARTA | B | VARTA | Modbus TCP | unit 255 | – | A |  |

## 9. Smart ekosystémy podobné Tuya

### Platformy a štandardy

| Ekosystém | Lokálne | Cloud | Čítanie / ovládanie | Energia | Vie prijať cudzie zariadenia | Obmedzenie |
|---|---|---|---|---|---|---|
| Tuya / Smart Life | LAN 3.1–3.5 + local_key | Tuya OpenAPI, zdieľanie cez QR | áno / áno | áno (zásuvky, merače) | áno: tuya_cloud_ha_bridge | Hub nevie LAN 3.5. local_key sa po re-párovaní zmení. Mnohé zariadenia dovolia len jedno lokálne spojenie. |
| eWeLink / SONOFF | DIY REST, LAN, eWeLink CUBE Open API V2 | eWeLink cloud | áno / áno | áno (POW, SPM) | áno: CUBE registrácia zariadení | CUBE API má iHost / CUBE OS; token po stlačení tlačidla. |
| Xiaomi / Mi Home | miIO UDP, centrálna brána | Xiaomi OAuth (oficiálna integrácia) | áno / áno | čiastočne | nie | Licencia oficiálnej integrácie obmedzuje použitie (overiť pred prevzatím). |
| Samsung SmartThings | – | REST API | áno / áno | čiastočne | áno: cez Matter | API je platené; bez aktívneho plánu nefunguje. |
| Google Home / Nest | – | SDM API (len Nest) | len Nest / len Nest | nie | áno: Matter alebo HA | Cudzie zariadenia z Google Home sa čítať nedajú cez SDM; Google ber ako cieľ, nie zdroj. |
| Apple Home / HomeKit | HAP (lokálne) | – | áno / áno | slabo | áno: HomeKit Bridge / Matter | HAP príslušenstvo sa páruje len s jedným ovládačom. |
| Amazon Alexa | – | Smart Home Skill | nie / nie | nie | áno: skill alebo Matter | Cieľ na hlas, nie zdroj dát. |
| Matter | IP/Thread | – | áno / áno | áno (1.3+) | áno: Matter bridge | Solár a batérie sú v špecifikácii od 1.4, platformy ich podporujú nerovnako. |
| Zigbee (Zigbee2MQTT / ZHA) | koordinátor | – | áno / áno | áno | nie | Jeden MQTT konektor pokryje stovky značiek. |
| Z-Wave JS | USB stick | – | áno / áno | áno | nie | – |
| Overkiz (Somfy TaHoma) | lokálne API (TaHoma) | Overkiz cloud | áno / áno | čiastočne | nie | Zaujímavé pre bojlery a tepelné čerpadlá Atlantic. |
| Netatmo / Legrand / BTicino | – | Netatmo Connect | áno / áno | áno | nie | – |
| Home Connect | lokálne len komunitne | Home Connect API | áno / áno | čiastočne | nie | Štart umývačky/práčky podľa PV. |
| myUplink (NIBE) | Modbus (podľa modelu) | myUplink API | áno / áno | áno | nie | – |
| CozyLife | LAN | ? | áno / áno | áno | nie | – |
| KNX | KNX/IP | – | áno / áno | áno | nie | – |

### Huby a firmvéry

| Ekosystém | Lokálne | Cloud | Čítanie / ovládanie | Energia | Vie prijať cudzie zariadenia | Obmedzenie |
|---|---|---|---|---|---|---|
| ESPHome | native API / MQTT | – | áno / áno | áno | nie | – |
| Tasmota / OpenBeken | MQTT, HTTP | – | áno / áno | áno | nie | OpenBeken neoverený. |
| Home Assistant | REST/WS | – | áno / áno | áno | áno: HomeKit, Google, Alexa, Matter | Najrýchlejšie pokrytie. Vyžaduje výber entít. |
| openHAB | REST | – | áno / áno | áno | áno | – |
| ioBroker | simple-api / MQTT | – | áno / áno | áno | áno | – |
| Homey | lokálne API (Pro) | Homey cloud | áno / áno | áno | áno: cez Matter | – |
| Hubitat | Maker API | – | áno / áno | áno | nie | – |
| Loxone | Miniserver | – | áno / áno | áno | nie | – |
| evcc | /api/state | – | áno / áno | áno | nie | Najlepší zdroj máp registrov (MIT). |
| SolarAssistant | MQTT | – | áno / áno | áno | nie | Platený box; rýchla cesta k off-grid značkám. |

### Výrobcovia

| Ekosystém | Lokálne | Cloud | Čítanie / ovládanie | Energia | Vie prijať cudzie zariadenia | Obmedzenie |
|---|---|---|---|---|---|---|
| Shelly | HTTP/RPC, WS, MQTT | Shelly Cloud | áno / áno | áno | nie; časť modelov ide von cez Matter | Najlepší lokálny pomer cena/otvorenosť. V hube len prvý kanál. |
| TP-Link Tapo / Kasa | KLAP / XOR 9999 | Tapo cloud (neoficiálne) | áno / áno | áno | nie; časť modelov ide von cez Matter | TPAP zatiaľ python-kasa nevie. Treba zapnúť Third-Party Compatibility. |
| Meross / Refoss | HTTP podpísané, RPC | Meross cloud | áno / áno | áno | nie; časť modelov ide von cez Matter | Oficiálna RPC integrácia pokrýva len vybrané modely. |
| Aqara | Zigbee, Matter | Aqara Open API (neoverené) | áno / áno | áno (zásuvky) | nie; časť modelov ide von cez Matter | Najjednoduchšie cez Zigbee2MQTT. |
| SwitchBot | BLE | Open API v1.1 | áno / áno | Plug Mini | nie; časť modelov ide von cez Matter | 10 000 volaní/deň. |
| IKEA DIRIGERA | lokálne HTTPS (komunitné) | – | áno / áno | INSPELNING | nie; bridge vyváža vlastné zariadenia cez Matter | – |
| Philips Hue | Hue bridge v2 API | Hue Remote API | áno / áno | nie | nie; bridge vyváža vlastné zariadenia cez Matter | – |
| Bosch Smart Home | SHC lokálne API | – | áno / áno | áno (zásuvky) | nie; časť modelov ide von cez Matter | – |
| FRITZ! Smart Home | AHA HTTP | – | áno / áno | áno | nie | – |
| Homematic IP | CCU / Access Point | HmIP cloud | áno / áno | áno | nie | – |
| Midea / MSmartHome | LAN protokol | MSmartHome (súkromné) | áno / áno | čiastočne | nie | Klimatizácie: dobrý spotrebič pre letné prebytky. |
| Haier hOn | – | hOn (súkromné) | áno / áno | čiastočne | nie | Haier v minulosti poslal takedown; právne riziko. |
| Gree / Daikin | LAN | Daikin Onecta | áno / áno | čiastočne | nie | – |
| LG ThinQ | – | ThinQ Connect API | áno / áno | čiastočne | nie | – |
| Miele | – | 3rd party API | áno / áno | čiastočne | nie | – |
| Viessmann ViCare | – | Viessmann API | áno / áno | áno | nie | – |
| Broadlink | LAN | – | áno / áno | SP zásuvky | nie | IR/RF ovládanie „hlúpych“ klimatizácií. |
| WiZ | UDP | – | áno / áno | zásuvky | nie; časť modelov ide von cez Matter | – |
| Govee | LAN (svetlá) | Govee API | áno / áno | nie | nie; časť modelov ide von cez Matter | – |
| VeSync | – | VeSync (súkromné) | áno / áno | zásuvky | nie | – |
| Wyze | – | súkromné | áno / áno | zásuvky | nie | – |
| Imou / EZVIZ | RTSP | Imou Open Platform | áno / čiastočne | nie | nie | Pre energetiku bez prínosu. |
| myStrom | REST | – | áno / áno | áno | nie | – |
| HomeWizard | lokálne API | – | áno / zásuvky | áno (P1, kWh) | nie | Lokálne API treba zapnúť. |

### Čo je dôležité pri Tuya

- **Tri cesty:** lokálne (rýchle, bez cloudu), cez `sk-` kľúč alebo cez vývojársky projekt.
- Hub zatiaľ nevie lokálny protokol **3.5**. Doplnenie (AES-GCM) otvorí novšie zariadenia bez cloudu.
- Skúšobný plán IoT Core treba obnovovať. Platí najviac 6 mesiacov a má mesačnú kvótu. Komunitné
  projekty hlásia aj dĺžku jeden mesiac, preto naň nestavaj trvalú prevádzku.
- `local_key` sa pri novom párovaní zmení. Mnohé zariadenia dovolia iba jedno lokálne spojenie, takže
  hub a LocalTuya sa môžu blokovať.

## 10. Ako to navzájom prepojiť

```mermaid
flowchart LR
  subgraph Zdroje
    I[Meniče<br>Modbus, V5, HTTP, PI30]
    B[Batérie, merače, P1]
    S[Zásuvky a spotrebiče<br>Tuya, Shelly, Tapo, Zigbee]
    H[Home Assistant, evcc]
  end
  HUB[SolarHub<br>spoločné metriky, roly,<br>pravidlá, bezpečnostná brána]
  subgraph Ciele
    M[MQTT + HA discovery<br>už existuje]
    X[Matter bridge]
    T[Aplikácia Tuya]
    E[eWeLink CUBE]
  end
  I --> HUB
  B --> HUB
  S <--> HUB
  H <--> HUB
  HUB --> M --> X
  M --> T
  HUB --> E
```

### Čo pôjde ktorým smerom

| Smer | Cesta | Čo prejde | Obmedzenie |
|---|---|---|---|
| Menič → Tuya zásuvka/bojler | hub číta menič, pravidlo spína Tuya | plné prepojenie | funguje už dnes pre Deye |
| Akýkoľvek menič → akýkoľvek spotrebič | nový vstup + existujúce pravidlá | plné prepojenie | najprv opraviť H1–H4 |
| Hub → Home Assistant | MQTT discovery | všetky merané hodnoty | dnes len čítanie |
| Hub → aplikácia Tuya | HA + oficiálny [tuya_cloud_ha_bridge](https://github.com/tuya/tuya_cloud_ha_bridge) | svetlá, spínače, klimatizácie, žalúzie, ohrev vody | **merané hodnoty (výkon, SOC) medzi typmi nie sú**; ide cez cloud Tuya |
| Hub → eWeLink CUBE | lokálne Open API V2, registrácia zariadenia | podľa kategórie zariadenia | treba iHost alebo CUBE OS |
| Hub → Apple, Google, Alexa, SmartThings | Matter bridge cez HA ([aktívny fork](https://github.com/RiDDiX/home-assistant-matter-hub)) alebo [Matterbridge](https://github.com/Luligu/matterbridge) | spínače, zásuvky, svetlá | solár a batéria len tam, kde ich platforma podporuje |
| Hub → Matter priamo | [rs-matter](https://github.com/project-chip/rs-matter) (Rust, Apache-2.0) | podľa vlastnej implementácie | najviac práce; až neskôr |
| Hub → evcc a iné EMS | MQTT alebo HTTP | výkon, SOC | profil na strane evcc |

### Pravidlá, bez ktorých sa to rozbije

1. **Jeden vlastník zariadenia.** Tá istá zásuvka príde aj cez Tuya aj cez Home Assistant. Hub musí
   spoznať duplicitu a povely posielať len jednou cestou.
2. **Značka pôvodu.** Čo hub vyviezol do Home Assistantu, nesmie si odtiaľ znova načítať. Inak vznikne
   slučka.
3. **Jeden regulátor batérie.** Ak batériu riadi evcc, aplikácia výrobcu aj hub, budú si prepisovať
   režim. Hub má byť predvolene len na čítanie.
4. **Roly namiesto značiek.** Pravidlo má hovoriť „hlavný merač“ a „bojler“, nie „Deye“ a „Tuya“.
   Potom výmena značky nezmení pravidlá.
5. **Čas merania.** Cloud mešká minúty. Rýchle pravidlá smú používať len lokálne zdroje.
6. **Obmedzený počet spojení.** SolarEdge a Kostal dovolia jedného Modbus klienta. Tam treba Modbus
   proxy alebo čítať cez už pripojený systém.

## 11. Odporúčané poradie

| Fáza | Čo | Prečo |
|---|---|---|
| 0 | H1–H6 z [hlavnej dokumentácie](../../EXPERIMENTAL-INTEGRATIONS.md) | bez toho sa dva meniče prepisujú |
| 1 | Modbus + SunSpec s profilmi; profily Deye 1F, Growatt, SolaX, Solis, Sofar, GoodWe | najviac značiek na jednotku práce |
| 2 | Home Assistant most + MQTT vstup, s výberom entít | naraz väčšina smart ekosystémov, ktoré HA podporuje |
| 3 | Tuya LAN 3.5, Shelly 3EM/Gen2, Tapo cez HA | najčastejšie zásuvky a merače |
| 4 | HTTP profily: Fronius, Enphase, sonnen, SENEC, Zendure, Indevolt, HomeWizard | malé, dobre popísané API |
| 5 | Victron MQTT, PI30, SRNE, MUST, EyeBond | off-grid |
| 6 | Cloud: FoxESS, SolisCloud, AlphaESS, iSolarCloud, Growatt | kde niet lokálnej cesty; pozor na kvóty |
| 7 | Vývoz: Matter, Tuya, eWeLink CUBE | pohodlie, nie základ |

**Čím overiť:** každý profil potrebuje jeden výpis registrov zo skutočného zariadenia a porovnanie
s displejom pri nabíjaní, vybíjaní, odbere aj dodávke. Bez toho ostáva „neoverené“.

## 12. Právne a licenčné poznámky

- **EU Data Act** platí od 12. 9. 2025 a dáva používateľovi právo na údaje z jeho pripojeného výrobku.
  Je to dobrý argument pri žiadosti o API. Neoprávňuje obchádzať prihlásenie ani ochrany. Nie je to
  právna rada. [Komisia: Data Act explained](https://digital-strategy.ec.europa.eu/en/factpages/data-act-explained)
- **Haier hOn:** výrobca v minulosti poslal autorovi integrácie výzvu na stiahnutie.
- **Xiaomi:** oficiálna integrácia má vlastnú obmedzujúcu licenciu pre nekomerčné použitie. Kód ani API
  odtiaľ neprenášaj do hubu, použi most cez Home Assistant.
- **Zápis do meniča** (sieťové ochrany, limity) môže porušiť podmienky pripojenia a záruku. Nové
  konektory majú ostať na čítanie.

## 13. Čo ostáva neoverené

- Protokoly značiek s dôkazom B a C (22) a 113 názvov v `inverters-unresolved.csv`.
- Podmienky cloudových API označené „neoverené“ alebo „komunitné“.
- Podpora solárnych a batériových typov v konkrétnych aplikáciách Matter. Zdroje sa v detailoch
  rozchádzajú; pred prácou otestovať na cieľovej platforme.

## 14. Zdroje

Dôkaz pre každú značku je v stĺpci `evidence_urls`. Hlavné zdroje: evcc, Home Assistant core
a dokumentácia, HACS, ha-solarman, homeassistant-solax-modbus, OpenEMS, openHAB, ioBroker, mpp-solar,
[zoznam CEC v NREL SAM](https://github.com/NREL/SAM), [SolarAssistant](https://solar-assistant.io/help/inverters).
Samostatne overené: [SmartThings API](https://blog.smartthings.com/smartthings-updates/a-new-enhanced-smartthings-api-experience/),
[Tuya IoT Core](https://support.tuya.com/en/help/_detail/Kf935glz5ekin),
[eWeLink CUBE Open API](https://ewelink.cc/ewelink-cube/introduce-open-api/document/),
[Matter 1.4](https://csa-iot.org/newsroom/matter-1.4-enables-more-capable-smart-homes/),
[Morningstar Modbus](https://www.morningstarcorp.com/technical-documents/),
[OutBack AXS Port](https://www.sunwize.com/wp-content/uploads/2020/03/axsport_specsheet.pdf).

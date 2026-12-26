---
name: pv-optimization-sources
description: Sourced facts about improving a solar system - panels, optimizers, dirt, battery care, Deye modes, EV charging, hot water, heat pumps, smart plugs and Slovak rules.
---

# Solar optimization with sources

Checked in December 2026. "Read" means the statement was read in the source itself; "summary" means it was seen only in an abstract, a page extract or a search result, so say "according to" and suggest checking it.

How to use it: first look at the described system and the measurements, then pick the topic. Free changes come first (settings, timing), then cleaning and shade, then new hardware. Never promise a gain in percent for this house; give the range from the source and say what has to be measured. Work on a roof, DC cables, the inverter or the battery is for a qualified installer.

## expected-production: Expected production and losses
Keywords: pvgis, vyrob, vyrab, expect, ocakav, ocekav, produc, produk, yield, vykon, ertrag, strat, loss, malo, clipping, kwp

- PVGIS gives a long-term average, not a forecast. One cloudy or snowy month far below it is normal; compare full days over weeks and the same months between years.
- PVGIS uses 14 % for all system losses by default: cables, inverter, dirt and similar (summary: [PVGIS manual](https://joint-research-centre.ec.europa.eu/photovoltaic-geographical-information-system-pvgis/getting-started-pvgis/pvgis-user-manual_en)).
- New systems in Germany reach a yearly performance ratio of 80-90 % including heat, dirt, shade, snow, cables and inverter (read: [Fraunhofer ISE, Aktuelle Fakten](https://www.ise.fraunhofer.de/content/dam/ise/de/documents/publications/studies/aktuelle-fakten-zur-photovoltaik-in-deutschland.pdf), section 16).
- Order of checks for low production: missing data, weather and snow, a full battery while export is off, shade at the same hour every day, one inverter input weaker than the other, inverter errors, dirt, panel fault.
- A flat top of `pv_power` around noon means the inverter limit or a full battery without export. A hybrid inverter can charge the battery with power above its AC limit at that time (read: [HTW Berlin 2025](https://solar.htw-berlin.de/wp-content/uploads/WENIGER-2025-Smarte-Ladestrategien.pdf)).

## orientation: Tilt and direction of the panels
Keywords: sklon, orient, smer, tilt, azimut, azimuth, neigung, ausricht, vychod, zapad, juh=, juzn, south, east=, west=, strech, strecha, roof, nachyl

- The yearly maximum is near south with about 40° in Freiburg (48° N) and it is flat: small deviations hardly change the yield (read: [Fraunhofer ISE](https://www.ise.fraunhofer.de/content/dam/ise/de/documents/publications/studies/aktuelle-fakten-zur-photovoltaik-in-deutschland.pdf), section 16.1). Moving existing panels for a few degrees is therefore rarely worth it.
- A west roof with 45° gives about 26 % less a year than a south roof with the same tilt; a vertical south wall about 29 % less, but with a much smaller difference between summer and winter (read: same source).
- East or west panels still make sense with high own consumption, because they move production to the morning or late afternoon (read: same source).
- For this house use the PVGIS estimate of each panel group instead of these German numbers.

## optimizers: Panel optimizers and shade
Keywords: optimizer, optimiser, optimizator, tien, tieni, zatien, stin=, stineni, zastin, shad, schatten, komin, chimney, strom=, stromy, bypass, mppt, string

- Little shade (chimney, pipe, at most 1 in 10 panels of a string around noon): a normal string inverter gives the highest yield and optimizers on every panel give less (read: [IEA PVPS T13-27:2024](https://iea-pvps.org/wp-content/uploads/2024/11/IEA-PVPS-T13-27_2024-Executive-Summary.pdf)).
- Light to medium shade: the difference between the variants is usually under 4 % a year. Optimizers only on the shaded panels are a good choice for medium shade (read: same source).
- More than 40 % of the panels shaded at once, or mixed directions with strings too short for a separate inverter input: optimizers on all panels work best (read: same source).
- University of Southern Denmark: promised extra yield was not confirmed; optimizers help mainly when one string has panels in different directions or large shadows cover whole panels for much of the day, and they add parts and connectors that can fail (read: [SDU 2019](https://www.sdu.dk/-/media/files/om_sdu/centre/cie/optimizer%20for%20pv%20modules%20ver11_final.pdf)).
- NREL, 542 systems with optimizers: average shading loss 8.3 % instead of about 13 % without them, about 36 % of the loss recovered (summary: [NREL 2014](https://www.nrel.gov/docs/fy15osti/63765.pdf)). These were shaded systems, so it does not contradict the results above.
- Bypass diodes already protect normal panels: one active diode costs about a third of that panel (read: IEA PVPS T13-27).
- Advice: optimizers yes = read per-panel data in their own app and look for one weak panel. Optimizers no = first remove the shade, then separate directions to different inverter inputs, and only then price optimizers for the shaded panels.

## soiling: Dirt and cleaning
Keywords: spin, spina, umy, cist, clean, dirt, dust, prach, soil, wasch, reinig, verschmutz, myti, trus, pel=, pollen

- Europe: a model gives about 0.9 % loss a year if rain cleans perfectly and about 5.3 % if rain cleans only 10 % of the dirt (summary: [Fernández Solas 2025](https://ideas.repec.org/a/eee/renene/v239y2025ics0960148124021542.html)). The world average was estimated at 3-4 % in 2018 (read: [IEA PVPS T13-21:2022](https://iea-pvps.org/key-topics/soiling-losses/)).
- Heavy rain cleans most of it. Panels with less than 15° tilt, bird droppings, leaves, soot and farm dust are the problem cases, and the lower edge gets dirtiest (read: [Fraunhofer ISE](https://www.ise.fraunhofer.de/content/dam/ise/de/documents/publications/studies/aktuelle-fakten-zur-photovoltaik-in-deutschland.pdf), section 16.3).
- Is cleaning worth it? Loss in kWh times the value of a kWh against the price of cleaning. Compare clear days before and after rain first.
- Nobody should climb on the roof because of an AI tip. No strong water jet on junction boxes; plan safe access first (summary: [AUVA M.plus 221](https://auva.at/media/junn43b0/mplus-221-montage-von-photovoltaikanlagen-inkl-checklisten_web.pdf)).

## temperature-ageing: Heat, snow and ageing of panels
Keywords: teplot, temperat, hork, horuc, prehri, vetran, ventil, sneh, snih, snow, schnee, starnut, degrad, zivotnost, aging, ageing, lifetime, zaruk

- Panels built into the roof without air behind them can be up to 15 °C hotter in full sun than free ones, and hot panels give less (summary: [PVGIS manual](https://joint-research-centre.ec.europa.eu/photovoltaic-geographical-information-system-pvgis/getting-started-pvgis/pvgis-user-manual_en)). Keep the gap behind the panels free of leaves and nests; the exact power loss per degree is in the panel's data sheet.
- Ageing: Fraunhofer ISE measured about 0.15 % power loss a year in 44 good roof systems and calls the usual 0.5 % rather careful (read: [Fraunhofer ISE](https://www.ise.fraunhofer.de/content/dam/ise/de/documents/publications/studies/aktuelle-fakten-zur-photovoltaik-in-deutschland.pdf), section 16.2). A worldwide review found a median of 0.5-0.6 % (summary: [Jordan 2016](https://www.osti.gov/biblio/1259256)).
- A drop of several percent in one year is therefore not ageing; look for a fault.
- Snow: no reliable number for Slovak roofs was found. Days with snow explain zero production; do not send anybody to the roof to remove it.

## battery: Battery charging and lifetime
Keywords: bater, batter, batt, akumul, akku, soc=, charge=, charging, laden, vybij, discharg, zaloh, reserve, lifepo, lfp

- Charging that waits for the midday peak instead of filling the battery in the morning shortens the time at high charge and extends battery life by 2 years on average (read: [HTW Berlin 2025](https://solar.htw-berlin.de/wp-content/uploads/WENIGER-2025-Smarte-Ladestrategien.pdf)). It needs a forecast; without one use a later or slower charge only in sunny months and keep the evening reserve.
- At night most homes draw under 300 W, and there even very good battery inverters fall below 90 % efficiency, under 95 % at 500 W (read: [HTW Stromspeicher-Inspektion 2026](https://solar.htw-berlin.de/wp-content/uploads/HTW-aquu-Stromspeicher-Inspektion-2026.pdf)). Charging from the grid pays only if the price difference covers these losses.
- Cold: one common LFP battery allows charging only from 0 to 50 °C (summary: [Pylontech US3000B](https://communityarchive.victronenergy.com/storage/attachments/pylontech-us3000b-plus-product-manual-20180717-com.pdf)). Use the limits of the installed battery and never work around its BMS.
- No reliable number was found for how charge level ages LFP cells at rest; do not quote one.

## deye-modes: Deye inverter modes
Keywords: deye, menic, stridac, invert, wechselricht, falownik, selling, export, dodavk, predaj, pretok, pretek, zero, tou=, rezim, mode=, work

Read in the official [Deye SUN-3-12K-SG05LP3-EU-SM2 manual](https://www.deyeinverter.com/deyeinverter/2026/10/30/BManualSUN-3-12K-SG05LP3-EU-SM220261029en.pdf), section 5.7. Other models differ.

- Selling First: sun power goes to the home, then the battery, then the grid. With Time of Use on, battery energy can be sold too.
- Zero Export To Load supplies only the backup output. Zero Export To CT also supplies the rest of the house and needs external current sensors or a meter.
- Solar Sell lets surplus go to the grid in both zero-export modes. With Solar Sell off and a full battery, production is cut and looks like a fault.
- Max Sell Power limits export. Zero-export Power is a small wanted import; 20-100 W is recommended.
- Energy pattern: Batt First or Load First decides who gets the sun first. With Grid Charge on it is always Load First.
- Time of Use: every slot has a target charge. Above it the battery discharges to the target, below it the grid charges only if Grid Charge is ticked. The manual says that with the grid present the battery discharges only when Time of Use is ticked; check it on the real unit before relying on it.
- Change one setting, write down the old value, watch a full day, then decide. Grid protection settings stay untouched.

## ev-charging: Charging an electric car from surplus
Keywords: ev=, elektromobil, elektroaut, auto=, auta=, wallbox, nabij, charger, evcc, vehicle, car=, ladestation

- The charging standard needs at least 6 A: 1.4 kW on one phase, 4.1 kW on three phases. Charging from surplus therefore starts much sooner on one phase (summary: [evcc](https://docs.evcc.io/en/features/solar-charging)).
- Start only after the surplus has lasted some minutes and stop with a delay, so passing clouds do not switch the charger all the time (same source).
- If export is forbidden, the inverter cuts production and no surplus is visible in `grid_power`. Then judge by a full battery and the sun, or raise the charging step by step.
- Decide what goes first: a small home battery empties into a car quickly. Stop the charger below the reserve (rule template `ev-stop-low-soc`).

## hot-water: Hot water and boiler
Keywords: bojler, boiler, ohriev, voda, vodu, vody, water, warmwasser, legionel, legionell, zasobnik, spirala

- Water is a cheap store: heat it in the solar window and block it in the evening peak (templates `pv-surplus-boiler`, `boiler-off-no-surplus`).
- Safety: British guidance asks for storage at 60 °C or more against legionella and warns of scalding above 44 °C at the tap (summary: [HSE](https://www.hse.gov.uk/legionnaires/hot-and-cold.htm)). It is written for workplaces, not a Slovak household rule. Never let a rule keep the tank lukewarm for days; plan a regular full heating also without sun and use a mixing valve.
- The boiler's own thermostat and safety valve must stay in use; the hub only allows or blocks the power.
- A 2 kW heater on a smart plug runs near the plug's limit for hours. Use a contactor installed by an electrician.

## heat-pump: Heat pump and SG Ready
Keywords: tepeln, cerpadl, heat, warmepumpe, waermepumpe, sg=, kuren, vykur, heating, klimatiz, chladen, cooling

- SG Ready 1.1 has three states: limit power, normal, and use surplus. The limit signal has priority over the surplus signal (read: [BWP interface 1.1](https://www.waermepumpe.de/fileadmin/user_upload/bwp_service/SG_ready/SG_Ready_Schnittstelle_1.1.pdf)).
- Danger of a wrong connection: in version 1.1 both contacts closed means limit; in the older version it meant start (older version: summary only). Find out the pump's version before wiring or writing a rule.
- Use long steps: do not switch a heat pump every few minutes, let it finish defrosting, and raise the water or room target by a little when there is surplus.
- Do not cut a heat pump's supply with a smart plug.

## smart-plugs: Smart plugs and standby
Keywords: zasuvk, plug, standby, pohotov, steckdose, tuya, spotrebic, applianc, prack, umyvack, gniazd

- Find the base load first: the lowest `load_power` between 2:00 and 4:00. Every 10 W all the time is about 88 kWh a year.
- A plug uses power too; Amazon states 0.88 W for its own (summary: [Amazon](https://digprjsurvey.amazon.co.uk/csad/help/node/G4KASLSDYMFN5RZS)). Switching off a device with less standby than that saves nothing.
- Keep well below the rated current printed on the plug, above all for heaters that run for hours. No heaters without supervision, no fridge, freezer, medical device or network box on a rule.
- Washing machine and dishwasher: use their own delayed start in the solar window; cutting the supply in the middle of a program can cause damage.

## slovakia: Slovak rules and tariffs
Keywords: slovensk, slovakia, distribu, zsd, vsd=, ssd=, urso, zakon, povolen, pripojen, tarif, dynamick, spot, virtual, legal, rules, law=

Rules change; check them with the distributor before spending money.

- Small source: up to 10.8 kW. ZSD connects it and changes the meter free of charge, but does not buy the surplus; that is a contract with a supplier (summary: [ZSD](https://www.zsdis.sk/Uvod/Online-sluzby/Fotovolticka-poradna)).
- In the VSD area the 10.8 kW counts for the inverter's AC power, not for the panels, and hybrid systems must be certified (summary: [VSD](https://www.vsds.sk/edso/domov/vyrobcovia-elektriny/pripojenie-zdroja/fotovolticka-poradna)). Adding panels or a battery can still need a notice to the distributor.
- Single-phase limits differ between distributors, so ask.
- Dynamic prices are voluntary for households and need a smart meter; the date from which every supplier must offer them was not confirmed (summary: [ÚRSO report](https://www.urso.gov.sk/data/files/1259_sprava_dynamicke_ceny_elektriny_10_2025_zverejnenie_na_webe.pdf)). They help only homes that can move consumption or have a battery.

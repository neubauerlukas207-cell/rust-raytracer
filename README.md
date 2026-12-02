# rust-raytracer

[![CI](https://github.com/neubauerlukas207-cell/rust-raytracer/actions/workflows/ci.yml/badge.svg)](https://github.com/neubauerlukas207-cell/rust-raytracer/actions/workflows/ci.yml)

Path tracer v Rustu, který počítá globální osvětlení simulací náhodných cest světla. Umí **matné povrchy, kov, sklo s lomem a Fresnelovým odrazem a plošná světla**, scény zrychluje **BVH stavěnou podle SAH** a pixely počítá **paralelně přes rayon**. Scéna se popisuje v TOML, výstupem je PNG.

![Ukázková scéna: skleněná, zlatá a matná koule na šachovnici se dvěma svítícími koulemi](docs/showcase.png)

<p align="center">
  <img src="docs/cornell.png" width="49%" alt="Cornellova krabice se skleněnou a chromovou koulí">
  <img src="docs/spheres.png" width="49%" alt="Stovky malých koulí z různých materiálů">
</p>

Všechny tři obrázky vyrenderovalo CI z `scenes/*.toml` (artefakt `renders` u každého běhu) – nejsou ručně upravené.

## Jak to funguje

```
 scéna.toml ──► Scene (serde + validace) ──► World ──► BVH (SAH)
                                               │
              pro každý řádek paralelně (rayon) ▼
 pixel ──► N náhodných paprsků z kamery ──► trace(): zásah → materiál → další odraz …
                                               │
                                               ▼
              lineární HDR buffer ──► expozice + ACES ──► sRGB ──► PNG
```

| Modul | Co dělá |
|---|---|
| `vec3.rs`, `ray.rs` | vektory, body, barvy a paprsky |
| `shapes.rs` | koule, rovnoběžník (quad), nekonečná rovina, kvádr ze šesti quadů |
| `aabb.rs` | obálky a slab test, který správně zvládá nulové složky směru (±∞) |
| `bvh.rs` | hierarchie obálek: SAH s 12 přihrádkami na osu, ploché pole uzlů, iterativní průchod nejdřív do bližšího potomka |
| `material.rs` | lambertovský rozptyl, (rozmazaný) kov, dielektrikum se Snellovým zákonem a přesnými Fresnelovými rovnicemi, emise |
| `camera.rs` | perspektivní kamera s tenkou čočkou (hloubka ostrosti) |
| `render.rs` | sledování cest s ruskou ruletou, paralelní render, tónové mapování |
| `rng.rs` | vlastní xoshiro256** – každý pixel má vlastní proud odvozený ze seedu a souřadnic |
| `scene.rs` | načtení TOML, výchozí hodnoty a validace se srozumitelnými chybami |

Pár detailů, na kterých záleží:

- **Sklo.** Na rozhraní se náhodně volí mezi odrazem a lomem s pravděpodobností danou Fresnelovou odrazivostí pro nepolarizované světlo (ne Schlickovou aproximací – ta je v testech jen pro srovnání). Za kritickým úhlem nastává totální odraz.
- **Ruská ruleta.** Od 4. odrazu se cesta ukončí s pravděpodobností úměrnou zbývajícímu útlumu a přeživší cesty se zesílí, takže odhad zůstává nestranný. Bílé sklo se tak nikdy předčasně neukončí.
- **Determinismus.** Generátor náhodných čísel je vlastní a pro každý pixel nezávislý, takže stejný seed dá bit po bitu stejný obrázek bez ohledu na počet vláken a pořadí, ve kterém je rayon zpracuje.
- **BVH bez kompromisů v přesnosti.** Render s BVH a bez ní je bit po bitu stejný – ověřuje to test i CI.

## Formát scény

```toml
[render]
width = 800
height = 450
samples = 1024          # vzorků na pixel
max_depth = 16
seed = 2026
tonemap = "aces"        # nebo "clamp"
sample_clamp = 12       # volitelné omezení „fireflies“

[camera]
look_from = [0, 1.7, 7.2]
look_at = [0, 0.85, 0]
vfov = 32               # svislý zorný úhel ve stupních
aperture = 0.08         # 0 = vše ostré

[background]
type = "gradient"       # nebo "solid" s color = [...]
bottom = [0.95, 0.72, 0.55]
top = [0.16, 0.3, 0.66]

[materials.floor]
type = "diffuse"
albedo = { even = [0.8, 0.78, 0.74], odd = [0.1, 0.1, 0.12], scale = 1.0 }  # nebo [r, g, b]

[materials.glass]
type = "glass"          # dále "metal" (albedo, fuzz) a "emissive" (color, strength)
ior = 1.5

[[objects]]
type = "sphere"         # dále "quad" (corner, u, v), "box" (min, max), "plane" (point, normal)
center = [0, 1, 0]
radius = 1
material = "glass"
```

Překlep v názvu pole, neznámý materiál nebo nesmyslná hodnota (záporný poloměr, `fuzz > 1`, rovnoběžné hrany quadu…) skončí chybou s číslem objektu, ne tichým špatným obrázkem.

## Spuštění

Potřeba je Rust (verzi připíná `rust-toolchain.toml`).

```bash
cargo run --release -- scenes/showcase.toml -o showcase.png
cargo run --release -- scenes/cornell.toml -o cornell.png --samples 256 --width 300
```

```
Možnosti:
  -o, --output <soubor.png>  výstupní obrázek (výchozí render.png)
      --width <px>           přepíše šířku (výška se dopočítá podle poměru stran)
      --height <px>          přepíše výšku
      --samples <n>          počet vzorků na pixel
      --seed <n>             seed náhodných čísel
      --threads <n>          počet vláken (výchozí: všechna jádra)
      --no-bvh               bez akcelerační struktury (pro srovnání rychlosti)
  -q, --quiet                bez průběhu a statistik
```

## Testy

```bash
cargo test
```

**75 testů**, v CI běží spolu s `cargo fmt --check` a `cargo clippy -D warnings`:

- **Průsečíky** – koule (zvenku, zevnitř, tečna, interval `t`, nejednotkový směr), quad včetně zkoseného rovnoběžníku a hran, rovina (rovnoběžný paprsek, paprsek v rovině, zadní strana), AABB (paprsky rovnoběžné s osou, roh, interval).
- **Property testy BVH (proptest)** – náhodné scény až se 150 koulemi, quady a rovinami: BVH musí vrátit *přesně* stejný zásah jako průchod hrubou silou, respektovat interval `t` a nikdy neminout kouli, na kterou paprsek míří.
- **Optika** – zákon odrazu, Snellův zákon pro náhodné úhly a indexy lomu, totální odraz, Fresnel (kolmý dopad 4 %, Brewsterův úhel, reciprocita), statistiky materiálů (sklo odráží 4 % paprsků, lambertovský rozptyl má E[cos θ] = 2/3).
- **Render** – stejný seed → bit po bitu stejný obrázek, 1 vs. 4 vlákna → stejný obrázek, BVH vs. hrubá síla → stejný obrázek; *white furnace test*: matná koule s albedem 0,5 v bílém prostředí má přesně 0,5, čiré sklo energii zachová.
- **Scény** – výchozí hodnoty, všechny typy objektů a materiálů, chybová hlášení a validace.

Že testy opravdu něco hlídají, jsem ověřil schválně zanesenými chybami v CI na dočasných větvích: zahozený vzdálenější potomek v průchodu BVH (zachytily všechny tři property testy), `/` místo `*` ve vzorci lomu (Snellův zákon) a albedo vynásobené 0,9 (statistika rozptylu).

## Výkon

Měřeno v CI (GitHub Actions, 2 vlákna), release build. Časy mezi běhy kolísají podle zatížení runneru až o desítky procent.

| Scéna | Rozlišení | Vzorků/px | Čas |
|---|---|---|---|
| `showcase.toml` (25 primitiv) | 800×450 | 1024 | 1,3–2,3 min (2,7–4,7 M cest/s) |
| `cornell.toml` (14 primitiv) | 500×500 | 2048 | 4–7 min (1,2–2,2 M cest/s) |
| `spheres.toml` (487 primitiv, BVH s 971 uzly) | 800×450 | 256 | ~63 s (1,5 M cest/s) |

Na scéně s 487 koulemi je render s BVH **11× rychlejší** než hrubou silou (200×112 px, 16 vzorků: 0,26 s proti 2,90 s) a výsledné PNG jsou bajt po bajtu stejné. Souhrn s časy je u každého běhu CI.

## Omezení a další kroky

Světla se zasahují jen náhodou, takže malé zdroje světla dávají šum (Cornellova krabice potřebuje tisíce vzorků). Přirozeným dalším krokem je **next event estimation** (přímé vzorkování světel) a *multiple importance sampling*. Dále chybí instance a transformace (otočený kvádr), trojúhelníkové sítě (OBJ), textury z obrázků a průběžný náhled. Sklo zatím nepohlcuje světlo podle tloušťky (Beerův zákon) – barvu dává jen konstantní `tint`.

## Licence

MIT

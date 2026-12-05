# Matériaux PBR justes

> Adapté de EL4CTEO/blender-skills (MIT), compétence `blender-pbr-materials` et ses valeurs mesurées ; licence :
> `LICENSE-blender-skills.md` (© 2026 EL4CTEO). Exemple vérifié : `blender:caisse_munitions`.

## Ce qui arrive dans Roblox

`pop_materiau(nom, couleur, rugosite, metal)` crée un Principled BSDF sans texture. L'export FBX de POP emporte la
couleur de base, la rugosité et le métal du Principled ; Roblox fait une MeshPart par objet, avec une seule texture de couleur (`TextureID`) ou une SurfaceAppearance (PBR),
mais la reprise exacte des valeurs n'est **pas encore vérifiée** sur le vrai Roblox. Ne comptez pas sur les nœuds
procéduraux (bruit, mélange, maths) : **ils ne s'exportent pas**. Le moins de matériaux possible : chacun est un
appel de rendu de plus (Roblox : un seul matériau par MeshPart).

## Les règles (ce qui fait « faux » quand on les oublie)

1. **Métal binaire** : `metal=0` (diélectrique) ou `1` (métal nu). Un métal peint est un diélectrique.
2. **Couleur de base = albédo sans lumière** : pas d'ombre ni de reflet peints. Diélectriques entre sRGB ~30 et
   ~240 (charbon ≈ 50, neige ≈ 240), jamais noir pur ni blanc pur. Métaux : clairs, sRGB 180 à 255, jamais sombres.
3. **La rugosité porte le réalisme** : elle varie d'un matériau à l'autre (0,1 chrome… 0,95 béton).
4. Laissez IOR 1,5 et `Specular IOR Level` 0,5 pour presque tous les diélectriques.
5. Couleurs : `pop_materiau` prend du `#RRGGBB` (sRGB) et le convertit en linéaire. Une valeur passée en `(r, g, b)`
   est **linéaire** (0 à 1).

## Valeurs mesurées

### Métaux (`metal=1`, couleur = réflectance)

| Métal | sRGB | Rugosité |
|---|---|---|
| Argent | `#FCFAF5` | 0,1 à 0,3 |
| Aluminium | `#F5F6F6` | 0,2 à 0,5 |
| Or | `#FFE29B` | 0,1 à 0,35 |
| Cuivre | `#FAD0C0` | 0,2 à 0,45 |
| Laiton | `#F4E4AD` | 0,2 à 0,4 |
| Fer, acier | `#C4C7C7` | 0,3 à 0,6 |
| Chrome | `#C4C5C4` | 0,02 à 0,15 |
| Titane | `#C2BBB1` | 0,3 à 0,5 |

### Diélectriques (`metal=0`)

| Matériau | sRGB (environ) | Rugosité |
|---|---|---|
| Caoutchouc noir, charbon | `#323232` | 0,8 à 0,95 |
| Asphalte neuf / usé | `#3C3C3C` / `#5A5A5A` | 0,8 à 0,95 |
| Plastique noir / blanc | `#262626` / `#DCDCDC` | 0,3 à 0,6 / 0,2 à 0,5 |
| Béton | `#86837C` | 0,8 à 0,95 |
| Brique rouge | `#96503C` | 0,8 à 0,9 |
| Chêne brut | `#A0784F` | 0,6 à 0,8 (verni 0,2) |
| Tissu | couleur ≤ 230 | 0,8 à 1,0 |
| Cuir | couleur | 0,4 à 0,7 |
| Herbe, mousse | `#4B6E2D` | 0,6 à 0,8 |
| Sable | `#BEAA82` | 0,8 à 0,95 |
| Neige | `#F0F0F0` | 0,6 à 0,8 |
| Peinture de voiture | couleur | 0,3 à 0,5 |
| Céramique | `#E6E6E1` | 0,05 à 0,2 |

Verre et eau (transmission) : l'export FBX ne garde pas la transparence de façon fiable ; faites une couleur
claire et réglez la transparence de la MeshPart dans Studio (`Transparency`).

## Principled BSDF (noms des entrées)

`Base Color`, `Metallic`, `Roughness`, `IOR`, `Alpha`, `Normal`, `Specular IOR Level`, `Transmission Weight`,
`Coat Weight`, `Sheen Weight`, `Emission Color` / `Emission Strength`, `Subsurface Weight`. Les anciens noms
(`Specular`, `Transmission`, `Emission`) n'existent plus.

## Textures

Une image branchée dans le matériau (nœud Image Texture) part avec le modèle en `T_<nom>.png`, à côté du FBX, et
s'importe dans le même dossier que le mesh (#972, `blender:cuisson`). Règles : couleur
de base et émission en sRGB, tout le reste (rugosité, métal, normales, occlusion, ORM) en **Non-Color** ; ORM pour
Unreal = R occlusion, V rugosité, B métal ; normales au format **DirectX** pour Unreal (vert inversé par rapport à
Blender) ; puissances de 2, 2K au plus ; PNG, jamais de JPEG pour une carte de normales.

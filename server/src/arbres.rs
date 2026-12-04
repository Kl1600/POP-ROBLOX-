//! Modèle à arbres (#72) : gradient boosting d'arbres de régression sur la perte logistique, en Rust, sans service
//! externe (l'IA de POP reste locale). Il capte les effets combinés des signaux que la régression logistique additionne.
//! Il est entraîné chaque jour à côté de l'actuel et n'est utilisé que s'il fait mieux sur des maps jamais vues.
use serde::{Deserialize, Serialize};

/// Nombre d'arbres, profondeur, pas d'apprentissage, taille minimale d'une feuille, seuils essayés par signal.
const ARBRES: usize = 80;
const PROFONDEUR: usize = 3;
const PAS: f64 = 0.1;
const FEUILLE_MIN: usize = 8;
const SEUILS: usize = 16;

/// Un nœud : feuille (`signal` vide) ou séparation sur `signal` < `seuil`. `valeur` est la sortie de l'arbre si l'on
/// s'arrêtait à ce nœud ; l'écart entre un nœud et son enfant dit quel signal fait monter ou baisser la chance
/// (méthode de Saabas).
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Noeud {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signal: Option<usize>,
    #[serde(default)]
    pub seuil: f64,
    pub valeur: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gauche: Option<Box<Noeud>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub droite: Option<Box<Noeud>>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Foret {
    /// Logit de départ (part des maps qui ont percé).
    pub base: f64,
    pub arbres: Vec<Noeud>,
    /// Gain total de chaque signal (importance), dans l'ordre des signaux.
    pub importance: Vec<f64>,
}

fn sigmoid(v: f64) -> f64 {
    1.0 / (1.0 + (-v).exp())
}

/// Seuils candidats d'un signal : quantiles des valeurs des lignes `idx`.
fn seuils(x: &[Vec<f64>], idx: &[usize], k: usize) -> Vec<f64> {
    let mut v: Vec<f64> = idx
        .iter()
        .map(|&i| x[i][k])
        .filter(|v| v.is_finite())
        .collect();
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v.dedup();
    if v.len() < 2 {
        return vec![];
    }
    let n = SEUILS.min(v.len() - 1);
    (1..=n)
        .map(|j| {
            let i = j * (v.len() - 1) / (n + 1);
            (v[i] + v[i + 1]) / 2.0
        })
        .collect()
}

/// Valeur d'une feuille (pas de Newton) : somme des gradients sur somme des hessiennes, avec un léger lissage.
fn feuille(g: &[f64], h: &[f64], idx: &[usize]) -> f64 {
    let (sg, sh): (f64, f64) = idx
        .iter()
        .fold((0.0, 0.0), |a, &i| (a.0 + g[i], a.1 + h[i]));
    sg / (sh + 1.0)
}

fn gain(g: &[f64], h: &[f64], idx: &[usize]) -> f64 {
    let (sg, sh): (f64, f64) = idx
        .iter()
        .fold((0.0, 0.0), |a, &i| (a.0 + g[i], a.1 + h[i]));
    sg * sg / (sh + 1.0)
}

fn construire(
    x: &[Vec<f64>],
    g: &[f64],
    h: &[f64],
    idx: &[usize],
    signaux: &[usize],
    profondeur: usize,
    importance: &mut [f64],
) -> Noeud {
    let valeur = PAS * feuille(g, h, idx);
    let mut noeud = Noeud {
        signal: None,
        seuil: 0.0,
        valeur,
        gauche: None,
        droite: None,
    };
    if profondeur == 0 || idx.len() < 2 * FEUILLE_MIN {
        return noeud;
    }
    let parent = gain(g, h, idx);
    let mut meilleur: Option<(f64, usize, f64)> = None;
    for &k in signaux {
        for s in seuils(x, idx, k) {
            let (gi, di): (Vec<usize>, Vec<usize>) = idx.iter().partition(|&&i| x[i][k] < s);
            if gi.len() < FEUILLE_MIN || di.len() < FEUILLE_MIN {
                continue;
            }
            let gn = gain(g, h, &gi) + gain(g, h, &di) - parent;
            if gn > 1e-9 && meilleur.map(|m| gn > m.0).unwrap_or(true) {
                meilleur = Some((gn, k, s));
            }
        }
    }
    let Some((gn, k, s)) = meilleur else {
        return noeud;
    };
    importance[k] += gn;
    let (gi, di): (Vec<usize>, Vec<usize>) = idx.iter().partition(|&&i| x[i][k] < s);
    noeud.signal = Some(k);
    noeud.seuil = s;
    noeud.gauche = Some(Box::new(construire(
        x,
        g,
        h,
        &gi,
        signaux,
        profondeur - 1,
        importance,
    )));
    noeud.droite = Some(Box::new(construire(
        x,
        g,
        h,
        &di,
        signaux,
        profondeur - 1,
        importance,
    )));
    noeud
}

/// Sortie d'un arbre et part de chaque signal sur le chemin (en logit).
fn parcourir(n: &Noeud, f: &[f64], contrib: &mut [f64]) -> f64 {
    let mut cur = n;
    loop {
        let (Some(k), Some(g), Some(d)) =
            (cur.signal, cur.gauche.as_deref(), cur.droite.as_deref())
        else {
            return cur.valeur;
        };
        let suivant = if f.get(k).copied().unwrap_or(0.0) < cur.seuil {
            g
        } else {
            d
        };
        if let Some(c) = contrib.get_mut(k) {
            *c += suivant.valeur - cur.valeur;
        }
        cur = suivant;
    }
}

/// Entraîne la forêt sur les lignes `idx` de `x` (signaux bruts, dans l'ordre de SIGNAUX), avec `y` = 1 si la map a
/// percé. Seuls les `signaux` donnés servent aux séparations.
pub fn entrainer(x: &[Vec<f64>], y: &[f64], idx: &[usize], signaux: &[usize]) -> Foret {
    let d = x.first().map(|r| r.len()).unwrap_or(0);
    let p0 = (idx.iter().map(|&i| y[i]).sum::<f64>() / idx.len().max(1) as f64).clamp(0.01, 0.99);
    let base = (p0 / (1.0 - p0)).ln();
    let mut sortie = vec![base; x.len()];
    let mut importance = vec![0.0; d];
    let mut arbres = vec![];
    for _ in 0..ARBRES {
        let (mut g, mut h) = (vec![0.0; x.len()], vec![0.0; x.len()]);
        for &i in idx {
            let p = sigmoid(sortie[i]);
            g[i] = y[i] - p;
            h[i] = p * (1.0 - p);
        }
        let arbre = construire(x, &g, &h, idx, signaux, PROFONDEUR, &mut importance);
        for &i in idx {
            sortie[i] += parcourir(&arbre, &x[i], &mut vec![0.0; d]);
        }
        arbres.push(arbre);
    }
    Foret {
        base,
        arbres,
        importance,
    }
}

impl Foret {
    /// Probabilité de percer et part de chaque signal (en logit, dans l'ordre de SIGNAUX).
    pub fn proba(&self, f: &[f64]) -> (f64, Vec<f64>) {
        let mut contrib = vec![0.0; self.importance.len()];
        let v = self.base
            + self
                .arbres
                .iter()
                .map(|a| parcourir(a, f, &mut contrib))
                .sum::<f64>();
        (sigmoid(v), contrib)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un effet combiné (percer seulement si les deux signaux sont forts) : une somme pondérée ne le capte pas, les
    /// arbres si.
    #[test]
    fn capte_un_effet_combine() {
        let mut x = vec![];
        let mut y = vec![];
        for i in 0..400 {
            let a = (i % 20) as f64 / 20.0;
            let b = ((i / 20) % 20) as f64 / 20.0;
            x.push(vec![a, b, 0.5]);
            y.push(if a > 0.6 && b > 0.6 { 1.0 } else { 0.0 });
        }
        let idx: Vec<usize> = (0..x.len()).collect();
        let f = entrainer(&x, &y, &idx, &[0, 1, 2]);
        let (fort, c) = f.proba(&[0.9, 0.9, 0.5]);
        let (faible, _) = f.proba(&[0.9, 0.1, 0.5]);
        assert!(fort > 0.7 && faible < 0.2, "fort {fort}, faible {faible}");
        assert!(c[0] > 0.0 && c[1] > 0.0 && c[2] == 0.0);
        assert_eq!(f.importance[2], 0.0);
        // La forêt se garde en JSON et se relit à l'identique.
        let g: Foret = serde_json::from_str(&serde_json::to_string(&f).unwrap()).unwrap();
        assert_eq!(g.proba(&[0.9, 0.9, 0.5]).0, fort);
    }
}

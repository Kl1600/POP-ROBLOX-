#!/usr/bin/env python3
"""Contrôle des traductions de l'interface web (#584).

Le français est la langue source ; l'anglais est dans web/src/i18n/app-en.ts (clé = phrase française).
L'outil liste :
  1. les textes passés à tr() / t() qui n'ont pas d'anglais dans app-en.ts ;
  2. le texte français écrit en dur dans le JSX (texte entre balises, placeholder, title, aria-label, label) ;
  3. les entrées de app-en.ts que plus aucun tr() n'utilise (information seulement : beaucoup servent aux messages du
     serveur, traduits par tx()).

  python tools/i18n.py            rapport
  python tools/i18n.py --check    code 1 s'il manque une traduction ou s'il reste du français en dur (CI)

Exceptions (noms propres, faux positifs) : une ligne par texte exact dans tools/i18n-ok.txt.
"""
import json
import re
import sys
from pathlib import Path

RACINE = Path(__file__).resolve().parent.parent
SRC = RACINE / "web" / "src"
EN_TS = SRC / "i18n" / "app-en.ts"
OK = Path(__file__).resolve().parent / "i18n-ok.txt"

CHAINE = r'"(?:[^"\\\n]|\\.)*"'
SIMPLE = r"'(?:[^'\\\n]|\\.)*'"
GABARIT = r"`(?:[^`\\$]|\\.|\$(?!\{))*`"


def lire_chaine(lit: str) -> str:
    """Valeur d'une chaîne JavaScript littérale ("…", '…' ou `…` sans ${})."""
    q, corps = lit[0], lit[1:-1]
    if q == '"':
        return json.loads(lit)
    if q == "'":
        corps = corps.replace('\\"', '"').replace('"', '\\"').replace("\\'", "'")
        return json.loads('"' + corps + '"')
    # Gabarit : retours à la ligne gardés tels quels.
    corps = corps.replace("\\`", "`").replace("\\$", "$")
    return json.loads('"' + corps.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n") + '"').replace("\\\\", "\\")


def cles_en() -> dict:
    cles = {}
    for ligne in EN_TS.read_text(encoding="utf-8").splitlines():
        m = re.match(r"^\s*(" + CHAINE + r")\s*:\s*(" + CHAINE + r"),?\s*$", ligne)
        if m:
            cles[json.loads(m.group(1))] = json.loads(m.group(2))
    return cles


def fichiers():
    for p in sorted(SRC.rglob("*")):
        if p.suffix in (".ts", ".tsx") and "i18n" not in p.parts and not p.name.endswith(".d.ts"):
            yield p


def importe_t(texte: str) -> bool:
    """Le fichier importe la fonction t de i18n/t (sinon un t(…) est une autre fonction)."""
    return bool(re.search(r"import\s*\{[^}]*\bt\b[^}]*\}\s*from\s*['\"][./]*i18n/t['\"]", texte))


APPEL = re.compile(r"(?<![\w.$])(tr|t)\(\s*(" + CHAINE + "|" + SIMPLE + "|" + GABARIT + ")", re.S)

# Français : lettres accentuées, ou mots courants du français (pas de l'anglais).
ACCENTS = re.compile(r"[éèêëàâçùûôîïœÉÈÊÀÇ]")
MOTS = re.compile(r"\b(le|la|les|des|une|un|du|de|en|au|aux|adresse|lien|nouveau|nouvelle|votre|vos|vous|nous|est|sont|pour|avec|sur|dans|pas|ou|et|ce|cette|qui|que|aucun|aucune|ici|déjà|encore|tâche|tâches|fichier|fermer|ouvrir|créer|ajouter|supprimer|enregistrer|annuler|retour|suivant|précédent|chargement)\b", re.I)


def francais(s: str) -> bool:
    s = s.strip()
    if len(s) < 2 or not re.search(r"[A-Za-zÀ-ÿ]", s):
        return False
    return bool(ACCENTS.search(s) or len(MOTS.findall(s)) >= 1 and len(s.split()) >= 2)


# Texte entre balises, y compris autour d'une valeur : <p>Texte {x} suite</p>.
def gabarit(s: str) -> bool:
    """Gabarit de code passé à t() (SVG, CSS, chemin, commande), pas un texte d'interface."""
    return not re.search(r"[A-Za-zÀ-ÿ]{2}", s) or bool(
        re.search(r"[<>=;]|\w\(|\dpx|^M\{|\{\w*[a-z]\w*\}|'[^']+',|\s--?[a-z]|^Bearer |^0 auto$|^allow-", s))


TEXTE_JSX = re.compile(r"(?:>|\})([^<>{}`]*[A-Za-zÀ-ÿ][^<>{}`]*)(?=<|\{)")
ATTRIBUT = re.compile(r"\b(placeholder|title|aria-label|label|alt)=(" + CHAINE + "|" + SIMPLE + ")")


def en_dur(p: Path, texte: str):
    if p.suffix != ".tsx":
        return []
    trouves = []
    # Gabarits sur plusieurs lignes (prompts, SVG) : vidés en gardant les retours à la ligne.
    texte = re.sub(r"`(?:[^`\\]|\\.)*`", lambda m: "``" + "\n" * m.group(0).count("\n"), texte)
    francais_seul = False
    for n, ligne in enumerate(texte.splitlines(), 1):
        code = ligne.strip()
        # Passage volontairement en français seulement (pages légales : la traduction est à part).
        if "i18n-fr-debut" in code or "i18n-fr-fin" in code:
            francais_seul = "i18n-fr-debut" in code
            continue
        if francais_seul:
            continue
        if code.startswith(("//", "*", "/*", "import ")):
            continue
        # Les chaînes du code (tr("… {0} …"), classes, URL) ne sont pas du texte JSX : on les vide avant de chercher.
        sans_chaines = re.sub(CHAINE + "|" + SIMPLE + r"|`[^`]*`", '""', ligne)
        for m in TEXTE_JSX.finditer(sans_chaines):
            s = m.group(1).strip()
            # Génériques TypeScript (Array<string>) ou comparaisons : pas du texte d'interface.
            if s and francais(s) and not re.search(r"[=;&|]|\)\s*$", s):
                trouves.append((n, s))
        for m in ATTRIBUT.finditer(ligne):
            s = lire_chaine(m.group(2))
            if francais(s):
                trouves.append((n, s))
    return trouves


def analyser():
    en = cles_en()
    ok = set()
    if OK.exists():
        ok = {l.rstrip("\n") for l in OK.read_text(encoding="utf-8").splitlines() if l.strip() and not l.startswith("#")}
    manquants, durs, utilises = [], [], set()
    for p in fichiers():
        texte = p.read_text(encoding="utf-8")
        avec_t = importe_t(texte)
        for m in APPEL.finditer(texte):
            if m.group(1) == "t" and not avec_t:
                continue
            try:
                cle = lire_chaine(m.group(2))
            except Exception:
                continue
            utilises.add(cle)
            # t() sert aussi à remplir des gabarits (SVG, CSS, commandes) : ceux-là ne se traduisent pas.
            if cle not in en and cle not in ok and not gabarit(cle):
                ligne = texte.count("\n", 0, m.start()) + 1
                manquants.append((p.relative_to(RACINE), ligne, cle))
        for ligne, s in en_dur(p, texte):
            if s not in ok:
                durs.append((p.relative_to(RACINE), ligne, s))
    inutiles = sorted(k for k in en if k not in utilises)
    return manquants, durs, inutiles


def main():
    check = "--check" in sys.argv
    manquants, durs, inutiles = analyser()
    if manquants:
        print(f"{len(manquants)} texte(s) tr() sans anglais dans web/src/i18n/app-en.ts :")
        for f, l, c in manquants:
            print(f"  {f}:{l}  {c!r}")
    if durs:
        print(f"{len(durs)} texte(s) français écrit(s) en dur (à passer par tr()) :")
        for f, l, s in durs:
            print(f"  {f}:{l}  {s!r}")
    if not check:
        print(f"{len(inutiles)} entrée(s) de app-en.ts sans tr() (souvent des messages du serveur, traduits par tx()).")
    if not manquants and not durs:
        print("Traductions complètes : aucun texte sans anglais, aucun français en dur.")
        return 0
    if check:
        print("Ajoutez l'anglais dans web/src/i18n/app-en.ts et passez le texte par tr() (AGENTS.md §5).")
    return 1 if check else 0


if __name__ == "__main__":
    sys.exit(main())

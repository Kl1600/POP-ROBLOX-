#!/usr/bin/env python3
"""Documentation publique (#784) : génère web/public/llms.txt et llms-full.txt à partir de web/public/doc/.

Le contenu est dans web/public/doc/{fr,en}/<page>.md, l'ordre dans web/public/doc/sommaire.json.

  python tools/docs.py            régénère llms.txt et llms-full.txt
  python tools/docs.py --check    code 1 si une page manque dans une langue, si un lien /docs/… est cassé
                                  ou si llms.txt / llms-full.txt ne sont pas à jour
"""
import json
import re
import sys
from pathlib import Path

RACINE = Path(__file__).resolve().parent.parent
DOC = RACINE / "web" / "public" / "doc"
PUB = RACINE / "web" / "public"
SITE = "https://pop-uefn.com"
LANGUES = ("fr", "en")


def sommaire():
    return json.loads((DOC / "sommaire.json").read_text(encoding="utf-8"))


def premiere_phrase(md: str) -> str:
    for ligne in md.splitlines():
        l = ligne.strip()
        if l and not l.startswith(("#", ">", "|", "-", "`")):
            return l.split(". ")[0].rstrip(".") + "."
    return ""


def generer():
    s = sommaire()
    llms = ["# POP Forge", "",
            "> POP Forge est l'espace de travail des créateurs de maps Fortnite (UEFN) et de leurs studios, sur leur PC. "
            "POP Forge is the workspace for Fortnite (UEFN) map creators and their studios, on their PC.", "",
            "Documentation publique, en français et en anglais. Chaque page existe en Markdown brut. "
            "Public documentation in French and English; every page is available as raw Markdown.", ""]
    complet = []
    for lang in LANGUES:
        llms.append(f"## Documentation ({lang})")
        llms.append("")
        for sec in s:
            for p in sec["pages"]:
                md = (DOC / lang / f"{p['slug']}.md").read_text(encoding="utf-8")
                llms.append(f"- [{p['titre'][lang]}]({SITE}/doc/{lang}/{p['slug']}.md): {premiere_phrase(md)}")
                complet.append(f"<!-- {SITE}/docs/{lang}/{p['slug']} -->\n{md.strip()}\n")
        llms.append("")
    llms += ["## Connexion MCP", "", f"- Adresse MCP / MCP address: {SITE}/mcp", ""]
    return "\n".join(llms), "\n---\n\n".join(complet)


def verifier() -> list:
    err = []
    s = sommaire()
    slugs = {p["slug"] for sec in s for p in sec["pages"]}
    for lang in LANGUES:
        for slug in slugs:
            f = DOC / lang / f"{slug}.md"
            if not f.exists():
                err.append(f"page manquante : {f.relative_to(RACINE)}")
                continue
            for lien in re.findall(r"\]\(/docs/(\w+)/([\w-]+)", f.read_text(encoding="utf-8")):
                if lien[0] not in LANGUES or lien[1] not in slugs:
                    err.append(f"lien cassé dans {f.relative_to(RACINE)} : /docs/{lien[0]}/{lien[1]}")
        for f in (DOC / lang).glob("*.md"):
            if f.stem not in slugs:
                err.append(f"page absente du sommaire : {f.relative_to(RACINE)}")
    return err


def main():
    err = verifier()
    if err:
        print("\n".join(err))
        sys.exit(1)
    llms, complet = generer()
    if "--check" in sys.argv:
        a_jour = (PUB / "llms.txt").exists() and (PUB / "llms.txt").read_text(encoding="utf-8") == llms \
            and (PUB / "llms-full.txt").exists() and (PUB / "llms-full.txt").read_text(encoding="utf-8") == complet
        if not a_jour:
            print("llms.txt / llms-full.txt pas à jour : lancez python tools/docs.py")
            sys.exit(1)
        print("Documentation complète dans les deux langues, liens et llms.txt à jour.")
        return
    (PUB / "llms.txt").write_text(llms, encoding="utf-8")
    (PUB / "llms-full.txt").write_text(complet, encoding="utf-8")
    print("llms.txt et llms-full.txt régénérés.")


if __name__ == "__main__":
    main()

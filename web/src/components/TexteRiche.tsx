import { Fragment, type ReactNode } from 'react'

/** Texte d'une IA mis en forme dans une bulle de discussion (#888) : paragraphes, listes, titres, **gras**, `code` et
 * blocs de code. Construit en éléments React, jamais en HTML brut : ce qu'écrit l'IA ne peut pas injecter de balises. */
export function TexteRiche({ texte }: { texte: string }) {
  return <div className="riche">{blocs(texte)}</div>
}

/** **gras** et `code` dans une ligne. */
function enLigne(t: string, cle: string): ReactNode[] {
  const out: ReactNode[] = []
  const re = /(\*\*[^*\n]+?\*\*|`[^`\n]+`)/g
  let dernier = 0, m: RegExpExecArray | null, n = 0
  while ((m = re.exec(t))) {
    if (m.index > dernier) out.push(t.slice(dernier, m.index))
    const x = m[0]
    out.push(x.startsWith('**') ? <strong key={cle + n++}>{x.slice(2, -2)}</strong> : <code key={cle + n++}>{x.slice(1, -1)}</code>)
    dernier = m.index + x.length
  }
  if (dernier < t.length) out.push(t.slice(dernier))
  return out
}

/** Lignes d'un paragraphe, avec leurs retours à la ligne. */
const lignes = (l: string[], cle: string) => l.map((x, i) => <Fragment key={i}>{i > 0 && <br />}{enLigne(x, `${cle}-${i}-`)}</Fragment>)

function blocs(texte: string): ReactNode[] {
  const src = texte.replace(/\r\n?/g, '\n').split('\n')
  const out: ReactNode[] = []
  let i = 0
  while (i < src.length) {
    const l = src[i]
    if (!l.trim()) { i++; continue }
    const k = 'b' + i
    // Bloc de code ``` … ```
    if (l.trimStart().startsWith('```')) {
      const code: string[] = []
      i++
      while (i < src.length && !src[i].trimStart().startsWith('```')) code.push(src[i++])
      i++
      out.push(<pre key={k}><code>{code.join('\n')}</code></pre>)
      continue
    }
    // Titre # … ### : une ligne en gras.
    const titre = /^#{1,6}\s+(.*)$/.exec(l)
    if (titre) { out.push(<p key={k} className="riche-titre">{enLigne(titre[1], k)}</p>); i++; continue }
    // Liste à puces ou numérotée : les lignes qui suivent le même modèle.
    const puce = /^\s*[-*•]\s+/, num = /^\s*(\d+)[.)]\s+/
    if (puce.test(l) || num.test(l)) {
      const ordonnee = num.test(l)
      const re = ordonnee ? num : puce
      const debut = ordonnee ? Number(num.exec(l)![1]) : 1
      const items: string[][] = []
      while (i < src.length && src[i].trim()) {
        if (re.test(src[i])) items.push([src[i].replace(re, '')])
        else if (items.length && /^\s+/.test(src[i])) items[items.length - 1].push(src[i].trim())
        else break
        i++
      }
      const li = items.map((x, j) => <li key={j}>{lignes(x, `${k}-${j}`)}</li>)
      out.push(ordonnee ? <ol key={k} start={debut}>{li}</ol> : <ul key={k}>{li}</ul>)
      continue
    }
    // Paragraphe : jusqu'à une ligne vide ou un autre bloc.
    const p: string[] = []
    while (i < src.length && src[i].trim() && !/^\s*([-*•]|\d+[.)])\s+|^#{1,6}\s|^\s*```/.test(src[i])) p.push(src[i++])
    if (!p.length) { p.push(src[i++]) }
    out.push(<p key={k}>{lignes(p, k)}</p>)
  }
  return out
}

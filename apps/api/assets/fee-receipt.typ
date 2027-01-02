// A fee receipt, made by `pdf.rs`. Everything it shows comes from /data.json, already in the language
// asked: names are data here, never markup. The look follows the panel's printed receipt.
#let d = json("/data.json")

#set document(title: d.title, date: none)
#set page(paper: "a5", margin: (x: 1.4cm, y: 1.3cm))
#set text(font: ("Noto Sans", "Noto Sans Devanagari"), size: 10pt, lang: d.lang)
#set par(leading: 0.6em)

#grid(
  columns: if d.logo { (auto, 1fr) } else { (1fr,) },
  column-gutter: 0.8em,
  align: horizon,
  ..if d.logo { (image("/logo.png", height: 1.4cm),) } else { () },
  [
    #text(size: 13pt, weight: "bold", d.school)
    #linebreak()
    #text(size: 11pt, weight: "bold", d.title)
    #if d.cancelled != "" [
      #linebreak()
      #text(size: 11pt, weight: "bold", d.cancelled)
    ]
  ],
)
#line(length: 100%, stroke: 0.5pt)

#grid(
  columns: (auto, 1fr),
  column-gutter: 1.2em,
  row-gutter: 0.7em,
  ..d.facts.map(f => (text(fill: luma(90), f.at(0)), text(weight: "bold", f.at(1)))).flatten(),
)

#v(0.6em)
#table(
  columns: (1fr, auto),
  stroke: (x, y) => (bottom: 0.5pt + black),
  inset: (x: 2pt, y: 5pt),
  align: (x, y) => if x == 1 { right + horizon } else { left + horizon },
  table.header(..d.head.map(h => text(weight: "bold", h))),
  ..d.lines.map(l => (
    {
      l.main
      if l.small != "" {
        linebreak()
        text(size: 8pt, fill: luma(90), l.small)
      }
    },
    l.amount,
  )).flatten(),
  text(weight: "bold", d.total.at(0)),
  text(size: 12pt, weight: "bold", d.total.at(1)),
)

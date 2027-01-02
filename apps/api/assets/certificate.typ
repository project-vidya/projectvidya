// A certificate or TC, made by `pdf.rs`, in English and in Hindi as the panel prints it. Everything it
// shows comes from /data.json: names are data here, never markup.
#let d = json("/data.json")
#let hi(body) = text(lang: "hi", body)

#set document(title: d.title, date: none)
#set page(paper: "a4", margin: (x: 1.6cm, y: 1.5cm))
#set text(font: ("Noto Sans", "Noto Sans Devanagari"), size: 11pt, lang: "en")
#set par(leading: 0.7em)

#grid(
  columns: if d.logo { (auto, 1fr) } else { (1fr,) },
  column-gutter: 1em,
  align: horizon,
  ..if d.logo { (image("/logo.png", height: 1.8cm),) } else { () },
  [
    #text(size: 16pt, weight: "bold", d.school)
    #if d.school_hi != "" [
      #linebreak()
      #hi(text(size: 14pt, d.school_hi))
    ]
    #if d.line != "" [
      #linebreak()
      #d.line
    ]
  ],
)
#line(length: 100%, stroke: 1.2pt)

#align(center)[
  #text(size: 15pt, weight: "bold", upper(d.title))
  #linebreak()
  #hi(text(size: 13pt, d.title_hi))
]

#grid(columns: (1fr, 1fr), d.number, align(right, d.date))

#if d.rows.len() > 0 {
  v(0.6em)
  table(
    columns: (1cm, 7cm, 1fr),
    stroke: 0.5pt + black,
    inset: (x: 5pt, y: 5pt),
    ..d.rows.map(r => (r.n, [#r.en \ #hi(r.hi)], r.value)).flatten(),
  )
} else {
  v(1.2em)
  par(d.text)
  v(0.4em)
  par(hi(d.text_hi))
  v(0.4em)
  par(d.purpose)
}

#v(4em)
#grid(
  columns: (1fr, 1fr),
  [#d.seal \ #hi(d.seal_hi)],
  align(right)[#d.signature \ #hi(d.signature_hi)],
)

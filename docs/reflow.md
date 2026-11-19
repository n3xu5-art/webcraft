# Reflow: turning a drawing into layout (WC-06)

**State:** designed 2026-11-18, not built. Briefs WC-06a to WC-06d in `docs/gaps.md` build it in
four steps. `docs/design.md` §3 says why: WebCraft writes no absolute positions, so anything drawn
freely has to become normal flow, a stack or a grid before it can be exported.

## 1. What it does, and what it doesn't

**Input:** one container's inner size and the rectangles of its children, as drawn, in the
container's coordinates. Nothing else: no tags, no text, no z-order.

**Output:** either a **proposal** (a layout for the container, the children's reading order, any
new groups, a size for each child, and notes on what was guessed), or **can't tell**, with the
reason. A proposal is shown to the designer, who accepts or edits it. Nothing is applied silently,
and accepting is one undoable step (that's the editor's part, WC-07).

**It is a pure function.** Same rectangles in, same proposal out, whatever order the children
were drawn in. It doesn't read or change the model; it only returns model values (`Layout`,
`Stack`, `Grid`, `Align`, `Length`) and child indices. So it can be built and tested now, before
there's an editor or a stored drawing.

**Not its job:**
- Overlapping layers (text over a picture, a badge on a card). These are refused with the pair
  that overlaps. The designer makes the picture a background, or a later brief adds stacked grid
  cells. WebCraft won't fall back to absolute positions.
- Rotation, and anything that isn't an axis-aligned rectangle.
- Choosing tags. A new group is proposed as a `Div` named "Row 1", "Column 2" and so on; the
  designer can make it a `header` or a `ul`.
- Several drawings of one page at different widths (§7).

## 2. Terms

- **Rect** `{ x, y, w, h }` in CSS pixels, from the container's top-left. A child with zero or
  negative width or height, or a value that isn't a finite number, makes the whole input
  **can't tell: bad rectangle**.
- **Tolerance** `TOL = 4.0` px. Two edges, gaps or sizes within `TOL` of each other count as
  equal. Hand-drawn layouts are a few pixels off; 4 px is the first value and the fixture tests
  (§8) decide whether it stays.
- **Main axis / cross axis:** for a row, x is main and y is cross; for a column, the reverse.
- **Band:** a child's extent on one axis, `[x, x + w]` or `[y, y + h]`. Two bands **overlap** when
  they share more than `TOL`.
- **Limits:** at most `MAX_CHILDREN = 500` children per container and `MAX_DEPTH = 16` levels of
  new groups. Over either: **can't tell: too many**. Every step is at most O(n²) in the children,
  so 500 stays well under a millisecond's worth of comparisons times a small constant.

## 3. The decision, in order

For one container, try each step in turn and stop at the first that fits:

1. **No children:** propose `Flow`. Done.
2. **Overlaps:** if two children's rectangles intersect by more than `TOL` on both axes, **can't
   tell: overlap**, naming the two child indices `(i, j)`, `i < j`, the lowest such pair (by
   `i`, then `j`).
3. **One child:** propose a column `Stack` (§4) with that child; the padding and alignment still
   carry information.
4. **A single row:** every pair of children overlaps on the y band (they share a horizontal
   strip), and sorted by x none overlaps the next on the x band. Propose a row (§4).
5. **A single column:** the same with axes swapped. Propose a column (§4).
6. **A grid:** §5.
7. **Cuts:** §6. Split the children into bands with clear gaps between them, propose a column of
   rows or a row of columns, and run the whole decision again inside each new group.

Rows are tried before columns only so the result is deterministic; with two or more children a
set can't be both (it would need to overlap on both bands, which step 2 already refused).

## 4. A stack: gap, padding, alignment and sizes

Given the children in main-axis order `c[0] … c[n-1]`, and the container's inner size `W × H`:

**Gaps.** `g[i] = start(c[i+1]) - end(c[i])` on the main axis. If every gap is within `TOL` of the
median gap, `gap = round(median)`. Otherwise `gap = round(median)` too, and the proposal carries
the note **uneven gaps** with the measured list, so the designer sees what was evened out.

**Measured space.** Main start `ms = start(c[0])`, main end `me = W - end(c[n-1])` (or `H` for a
column). Cross start `cs` = the smallest cross start of any child; cross end `ce` = the smallest
distance from any child's cross end to the container's edge. Each is rounded to a whole pixel, and
values within `TOL` of zero become zero.

**Padding or free space?** A drawing can't say whether space beside the content is padding (it
stays when the page changes width) or just room the container happens to have. The rule: on each
axis, a measured space larger than `FREE = max(48, the largest child's size on that axis)` is
**free space**; anything smaller is **padding**. A free side copies the padding of the other side
(designers pad symmetrically), or is 0 if both sides are free.

**Space between.** With two or more children, if `ms` and `me` are both padding and within `TOL`
of each other, and the median gap is more than `SPREAD = 3 ×` that padding, more than 48 px, *and*
wider than the largest child on the main axis, propose `main: SpaceBetween` with `gap = 0`. That's
the "logo at one end, menu at the other" pattern, which should stay at the edges when the page is
wider. The last condition came from review (WC-06c): without it, two cards flush with the edges
and 64 px apart would be pushed apart on a wider page, since 3 × a zero padding is nothing. 3 and
48 are first values for the fixtures to confirm.

**Main alignment otherwise:** `Start` unless only the start side is free (`End`) or both are
(`Center`). Equal paddings on both sides are padding, not centring.

**Cross alignment,** from the children against each other (the container's edges don't count,
because the padding was measured from the children):
- all cross starts within `TOL`: `Start`; else all centres: `Center`; else all ends: `End`
  (tried in that order, so children of equal height in a row read as `Start`);
- else `Start`, with the note **mixed alignment**.

`Stretch` is never proposed: from a single drawing it looks exactly like `Start` with equal sizes,
and `Start` doesn't make children grow when the container does, which is the less surprising
choice. The designer can pick it.

**Sizes.** The main axis is always `Auto`: one drawing can't tell "hugs its content" from "fills
what's left", so reflow doesn't guess, and the designer sets `Fill` where it's wanted. On the cross
axis, `Fill` is proposed only when the cross alignment is `Start` and the children don't all share
the same cross band (within `TOL`): then each child that spans from `cs` to the content's cross end
gets `Fill`, and the rest `Auto`. Otherwise all are `Auto`. Sharing one band, `Fill` would change
nothing and only add rules; centred or end-aligned, the child that spans does so only because it's
the largest, and `Fill` would stretch it (the first version of this rule made the widest of three
centred buttons full width, and a header's logo fill the bar's height).

Images are the exception the caller knows about and reflow doesn't: the editor gives an image
`Max(drawn width)` so it shrinks on small screens but never grows past what was drawn. An element
with no text and no children has no natural size to hug, so it keeps what it was drawn at: width
`Max(drawn width)` and height `Px(drawn height)`, unless the proposal made it `Fill`. Reflow
doesn't see tags or content, so these rules live where a proposal is applied (`edit`, WC-07k and
WC-07l). `Max` fills: along a row `style` starts it at its cap and lets it shrink (`flex: 0 1 <n>px`), and
for an image or across a column that doesn't stretch it takes the full width up to the cap (WC-07l).

**Settled while building (WC-06a).** Questions the rules above left open, now answered:
- Children are checked for bad rectangles before the container's own size, so a bad child's index
  is reported even when both are bad.
- A measured space or gap that comes out negative (a child drawn past the edge, or two touching by
  less than `TOL`) counts as 0.
- The median of an even number of gaps is the mean of the middle two; one child has gap 0.
  Rounding to whole pixels takes halves away from zero (20.5 becomes 21).
- In **space between**, "that padding" is the main-start padding (the two are within `TOL`).
- Children **share a cross band** when their cross starts are all within `TOL` and so are their
  cross ends. A child **spans** when its cross start is within `TOL` of `cs` and its cross end
  within `TOL` of the content's cross end (the container's size minus `ce`).

## 5. A grid

A grid is tried only when steps 4 and 5 fail and there are at least 4 children.

1. **Columns:** cluster the children's x starts (sorted, a new cluster when the next start is more
   than `TOL` past the cluster's first). Same for y starts as **rows**. Need at least 2 of each.
2. **Every child sits in one cell:** its x start is a column start and its y start a row start,
   and its right edge is within `TOL` of the end of that column's widest child. A child that spans
   two columns or rows means **no grid** (the model can't place spans yet; §9), so fall through to
   cuts.
3. **Filled in reading order:** the grid auto-places children left to right, top to bottom, so
   every row but the last must be full, and the last must be filled from its first column with no
   holes. Otherwise **no grid**.
4. **Tracks:** each column's width is its widest child. If all are within `TOL` of each other,
   every track is `Fr(1)`. Otherwise, if the widths are within `TOL × columns` of small whole ratios
   (each width divided by the narrowest, rounded, at most 4), use `Fr` of those ratios; otherwise
   `Px` of each width, with the note **fixed columns** (they won't reflow, and the designer should
   know).
5. **Gap:** the median of the gaps between neighbouring columns. If the median gap between rows
   differs from it by more than `TOL`, keep the column gap and add the note **row gap differs**
   (the model has one gap; §9).
6. **Padding** as for a stack, from the outermost children, with the free-space rule on each axis
   (a grid has no alignment, so a free side just copies the other, or is 0).
7. **Sizes:** every child is `Auto` both ways; the tracks size the cells.
8. **Items** in reading order, row by row and left to right in each row, with `Reordered` when
   that differs from the given order. Notes come in this order: `FixedColumns`, `RowGapDiffers`,
   `Reordered`.
9. Column gap: each column's start minus the previous column's end (its widest child's end). Row
   gap: each row's start minus the previous row's lowest end.

## 6. Cuts: nesting when nothing simpler fits

1. Look for **horizontal cuts:** y positions where no child's y band crosses. Sort children by y
   start; walk them keeping the furthest y end so far; a gap of more than `TOL` before the next
   start is a cut.
2. If there's at least one horizontal cut: the bands between cuts become a **column**, top to
   bottom, whose gap, padding and alignment come from §4 applied to the bands' bounding boxes. A band with one child is that child; a band with several becomes a **new group**
   (a `Div`, named "Row 1", "Row 2"… in order), whose rectangle is the band's children's bounding
   box. Each new group is then decided again from step 1, with its children's rectangles moved
   into the group's coordinates.
3. Otherwise look for **vertical cuts** the same way and make a **row** of columns ("Column 1"…).
4. If there are no cuts either way: **can't tell: tangled** (children that interlock, like a
   pinwheel). This is rare in real pages, and the designer can group by hand.

Horizontal cuts come first because pages are read top to bottom: a hero with text on the left and
a picture on the right, above three cards, becomes a column of [the hero row, the cards row], not
two columns.

Depth counts new groups inside new groups; past `MAX_DEPTH`, **can't tell: too many**.

**Settled before WC-06c:**
- The outer stack is §4's stack applied directly to the bands' bounding boxes, with the cut's
  direction as its main axis. It doesn't go through the row and column checks of §3, so bands
  that don't share a cross band (example 9) still make a stack, with **mixed alignment** noted.
- Each item of that stack, a child or a group, gets the size §4 gives its band. So `Item::Group`
  carries `width` and `height` like `Item::Child`.
- Groups are numbered 1, 2, … among the new groups of the container being cut, in reading order;
  a band of one child takes no number. Numbering starts again inside each group.
- A group's proposal is the whole decision (§3 steps 1–7) run on the group's size and its
  children moved into its coordinates. If it can't tell, neither can the container: the same
  `CantTell` is returned.
- **Reordered**, at every level: a proposal notes it when its items, in order, aren't in ascending
  order of the smallest original index each contains (a child's own index; a group's lowest).

## 7. Reading order and breakpoints

**Reading order is the output order.** The proposal lists the children in the order they'll be
written: by the stack's main axis, the grid's rows then columns, or the cuts' bands. Screen readers
and keyboards follow this order, so it must match what people see. If it differs from the
children's current order, the proposal carries the note **reordered**, and the editor shows the
new order before it's accepted. Right-to-left pages (from the site's language) reverse the
horizontal order; until the model has a direction, everything is left to right.

**Breakpoints.** Reflow works on one drawing at one width, and its result is the element's base
layout. The designer then changes a breakpoint's layout in the editor (a column becoming a row),
which is what `Overrides` already holds. Converting a second drawing of the same page at another
width into overrides is a later step: it works when both drawings give the same children in the
same reading order, and a different order can't be expressed honestly (CSS `order` would make the
screen reader's order differ from what's seen), so that case is refused.

## 8. Worked examples (these become the fixture tests)

Container 1000 × 600 unless said otherwise. `[x, y, w, h]`.

| # | Drawing | Expected |
|---|---|---|
| 1 | Menu: `[20,20,80,24] [120,20,80,24] [220,20,80,24]` in 400 × 64 | row, gap 20, padding 20 (the 100 px after the last item is free space), main `Start`, cross `Start`, all `Auto` |
| 2 | Header: logo `[24,16,120,32]`, menu `[700,22,276,20]` in 1000 × 64 | row, `SpaceBetween`, gap 0, padding `16 24`, cross `Center` (both centres at y 32), both `Auto` |
| 3 | Card: title `[16,16,268,32]`, text `[16,64,268,80]`, button `[16,160,100,40]` in 300 × 216 | column, gap 16, padding 16, main and cross `Start`; title and text `Fill` across, button `Auto` |
| 4 | Six cards in 3 × 2: x 0, 340, 680 (w 320), y 0, 260 (h 240), in 1000 × 500 | grid, 3 × `Fr(1)`, gap 20, padding 0 |
| 5 | Five cards: example 4 without the last one | grid, the last row part-filled from the left |
| 6 | Hero: heading `[40,40,440,60]`, text `[40,120,440,80]`, picture `[520,40,440,300]`; three cards `[40,400,293,160] [353,400,293,160] [667,400,293,160]` | a column (gap 60, padding 40) of two groups. "Row 1" `[40,40,920,300]`: a row (gap 40) of group "Column 1" `[0,0,440,160]` (a column, gap 20, of heading and text) and the picture, whose height is `Fill` (it's the tallest, at the start). "Row 2" `[40,400,920,160]`: a row of the three cards, gap 21 (the median of 20 and 21, rounded). No grid: card 1 starts in the heading's column but ends 147 px short of it |
| 7 | Example 1 with each value moved by up to ±3 px | a row of the same three in the same order; gap and padding within 3 px of example 1's |
| 8 | Two rectangles, the second starting inside the first | can't tell: overlap (0, 1) |
| 9 | Diagonal: `[0,0,100,100] [200,200,100,100]` in 300 × 300 | a column of both (a horizontal cut), gap 100, padding 0, main `Start`; cross `Start` with the note **mixed alignment**. Not space between: the gap isn't wider than a child |
| 10 | Example 3 with the children listed button, text, title | the same as example 3, with the note **reordered** |
| 11 | 501 children in a row | can't tell: too many, quickly |
| 12 | Four menu items like example 1's, gaps 20, 20, 36, in 500 × 64 | row, gap 20 (the median), note **uneven gaps** [20, 20, 36] |
| 13 | Three buttons in a column, centred: `[400,20,200,40] [425,80,150,40] [410,140,180,40]` in 1000 × 200 | column, gap 20, cross `Center`, padding `20 0` (the 400 px either side is free space), all `Auto` |
| 14 | Pinwheel: `[0,0,200,100] [200,0,100,200] [100,200,200,100] [0,100,100,200]` in 300 × 300 | can't tell: tangled (no overlap, no cut either way, and not a grid) |

**Property tests** (with `proptest`): generate a row, a column or a grid with random counts, sizes
and gaps, jitter every value by less than `TOL / 2`, shuffle the children, and assert the same
kind of layout comes back with the original order. Shrinking any value to NaN gives **can't tell:
bad rectangle**, never a panic.

## 9. What the model will need later (not now)

- `Grid` has one `gap` and auto-placement only. Separate row and column gaps, and children that
  span cells, are model changes for a later brief; until then reflow notes or refuses them.
- Storing where things were drawn (so the editor can rerun reflow) is WC-07's: probably a
  `drawn: Option<Rect>` on `Element`, read only while a container has no layout yet, and refused
  by export. Reflow doesn't need it: it takes rectangles as arguments.

## 10. The crate

`crates/reflow` (`webcraft-reflow`), depending on `webcraft-model` only.

```rust
pub struct Rect { pub x: f64, pub y: f64, pub w: f64, pub h: f64 }

pub fn propose(inner: (f64, f64), children: &[Rect]) -> Result<Proposal, CantTell>;

pub struct Proposal {
    pub layout: Layout,              // Flow, Stack or Grid, from webcraft-model
    pub items: Vec<Item>,            // in reading order
    pub notes: Vec<Note>,
}
pub enum Item {
    Child { index: usize, width: Length, height: Length },
    Group { name: String, rect: Rect, width: Length, height: Length, proposal: Proposal },  // a new Div; its items index the original children
}
pub enum Note { UnevenGaps(Vec<f64>), MixedAlignment, Reordered, FixedColumns, RowGapDiffers { column: f64, row: f64 } }
pub enum CantTell { BadRect(usize), Overlap(usize, usize), TooMany, Tangled }
// BadRect(usize::MAX) means the container's own size isn't a positive number.
```

All indices in a proposal, at any depth, refer to the original `children` slice, so the editor can
map them back to elements without tracking coordinates.

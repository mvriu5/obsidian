//! Vanilla crafting data, compiled once into bounded matchers. A recipe
//! always consumes one unit per occupied cell. Slot ownership and remaining
//! containers are handled by Inventory after the output has found a home.
use crate::stack::{Item, Stack};
use serde_json::Value;
use std::{collections::HashMap, sync::OnceLock};

static BOOK: OnceLock<Option<Book>> = OnceLock::new();

fn book() -> Option<&'static Book> {
    BOOK.get_or_init(|| crate::recipe_data::data().as_ref().and_then(Book::read))
        .as_ref()
}

pub fn summary() -> String {
    let Some(b) = book() else {
        return "Recipes: built-in crafting and smelting fallback".to_owned();
    };
    format!(
        "Recipes: {} shaped, {} shapeless, {} smelting ({} inputs), {} unsupported definitions in these categories",
        b.shaped,
        b.shapeless,
        b.smelting,
        b.furnace.len(),
        b.rejected
    )
}

pub fn smelt(item: Item) -> Option<Item> {
    book()?.furnace.get(&item).copied()
}

/// None activates the built-in fallback. An empty stack means the loaded
/// vanilla registry has no matching recipe for this exact grid.
pub fn craft(grid: &[Stack]) -> Option<Stack> {
    let book = book()?;
    (book.shaped + book.shapeless > 0).then(|| book.find(grid))
}

pub(crate) fn remainder(item: Item) -> Stack {
    match item.name() {
        "milk_bucket" | "water_bucket" | "lava_bucket" => Stack::new(Item::Bucket, 1),
        "honey_bottle" => Stack::new(Item::GlassBottle, 1),
        _ => Stack::default(),
    }
}

#[derive(Default)]
struct Book {
    by_count: [Vec<Recipe>; 10],
    furnace: HashMap<Item, Item>,
    shaped: usize,
    shapeless: usize,
    smelting: usize,
    rejected: usize,
}

struct Recipe {
    result: Stack,
    // Occupied cells in row-major order. Bits 0..8 indicate positions
    // within the normalized 3x3 rectangle. A zero mask denotes shapeless.
    mask: u16,
    ingredients: Vec<Ingredient>,
}
type Ingredient = Vec<Item>;

fn path(id: &str) -> &str {
    id.strip_prefix("minecraft:").unwrap_or(id)
}
fn ingredient(value: &Value, tags: &Value) -> Option<Ingredient> {
    let mut items = vec![];
    let entries = value
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_else(|| std::slice::from_ref(value));
    for element in entries {
        let id = element.as_str()?;
        if let Some(tag) = id.strip_prefix('#') {
            let names = tags.get(path(tag)).or_else(|| tags.get(tag))?.as_array()?;
            for name in names {
                if let Some(i) = Item::from_name(path(name.as_str()?))
                    && i != Item::Air
                {
                    items.push(i);
                }
            }
        } else if let Some(i) = Item::from_name(path(id))
            && i != Item::Air
        {
            items.push(i);
        }
    }
    items.sort_unstable_by_key(|i| i.id());
    items.dedup();
    (!items.is_empty()).then_some(items)
}

fn result(raw: &Value) -> Option<Stack> {
    let out = raw.get("result")?;
    let item = Item::from_name(path(out.get("id")?.as_str()?))?;
    let count = match out.get("count") {
        Some(v) => u8::try_from(v.as_u64()?).ok()?,
        None => 1,
    };
    if count == 0 || count > item.max_stack() {
        return None;
    }
    let mut stack = Stack::new(item, count);
    if let Some(components) = out.get("components") {
        for (key, value) in components.as_object()? {
            if path(key) != "suspicious_stew_effects" {
                return None;
            }
            let [effect] = value.as_array()?.as_slice() else {
                return None;
            };
            let duration = u16::try_from(effect.get("duration")?.as_u64()?).ok()?;
            if !stack.set_stew(effect.get("id")?.as_str()?, duration) {
                return None;
            }
        }
    }
    Some(stack)
}

impl Book {
    fn read(data: &Value) -> Option<Self> {
        let mut book = Self::default();
        for raw in data.get("recipes")?.as_object()?.values() {
            if book.add(raw, &data["tags"]).is_none() {
                book.rejected += 1;
            }
        }
        // Keep priority deterministic if otherwise identical definitions
        // exist. A pattern is more specific than an unordered ingredient list.
        for group in &mut book.by_count {
            group.sort_by_key(|r| r.mask == 0);
        }
        (book.shaped + book.shapeless + book.smelting > 0).then_some(book)
    }

    fn add(&mut self, raw: &Value, tags: &Value) -> Option<()> {
        match path(raw.get("type")?.as_str()?) {
            "crafting_shaped" => {
                let keys = raw.get("key")?.as_object()?;
                let rows = raw.get("pattern")?.as_array()?;
                if !(1..=3).contains(&rows.len()) {
                    return None;
                }
                let width = rows.first()?.as_str()?.chars().count();
                if !(1..=3).contains(&width) {
                    return None;
                }
                let mut spots = Vec::new();
                for (y, row) in rows.iter().enumerate() {
                    let line = row.as_str()?;
                    if line.chars().count() != width {
                        return None;
                    }
                    for (x, c) in line.chars().enumerate() {
                        if c != ' ' {
                            spots.push((x, y, ingredient(keys.get(&c.to_string())?, tags)?));
                        }
                    }
                }
                let left = spots.iter().map(|s| s.0).min()?;
                let top = spots.first()?.1;
                let mut mask = 0;
                let mut ingredients = Vec::with_capacity(spots.len());
                for (x, y, items) in spots {
                    mask |= 1 << ((y - top) * 3 + x - left);
                    ingredients.push(items);
                }
                self.by_count[ingredients.len()].push(Recipe {
                    result: result(raw)?,
                    mask,
                    ingredients,
                });
                self.shaped += 1;
            }
            "crafting_shapeless" => {
                let entries = raw.get("ingredients")?.as_array()?;
                if !(1..=9).contains(&entries.len()) {
                    return None;
                }
                let ingredients = entries
                    .iter()
                    .map(|v| ingredient(v, tags))
                    .collect::<Option<Vec<_>>>()?;
                self.by_count[ingredients.len()].push(Recipe {
                    result: result(raw)?,
                    mask: 0,
                    ingredients,
                });
                self.shapeless += 1;
            }
            "smelting" => {
                let out = result(raw)?;
                if out.count != 1 {
                    return None;
                }
                for item in ingredient(raw.get("ingredient")?, tags)? {
                    self.furnace.entry(item).or_insert(out.item);
                }
                self.smelting += 1;
            }
            _ => (),
        }
        Some(())
    }

    fn find(&self, grid: &[Stack]) -> Stack {
        let side = match grid.len() {
            4 => 2,
            9 => 3,
            _ => return Stack::default(),
        };
        let mut bounds = (side, 0, side);
        let mut count = 0;
        for (i, s) in grid.iter().enumerate() {
            if s.is_empty() {
                continue;
            }
            bounds.0 = bounds.0.min(i % side);
            bounds.1 = bounds.1.max(i % side);
            bounds.2 = bounds.2.min(i / side);
            count += 1;
        }
        if count == 0 {
            return Stack::default();
        }
        let (left, right, top) = bounds;
        let mut normal = [Item::Air; 9];
        let mut mirror = normal;
        let mut inputs = normal;
        let (mut mask, mut flipped, mut next) = (0u16, 0u16, 0);
        for (i, s) in grid.iter().enumerate() {
            if s.is_empty() {
                continue;
            }
            let row = (i / side - top) * 3;
            let x = row + i % side - left;
            let fx = row + right - i % side;
            normal[x] = s.item;
            mirror[fx] = s.item;
            mask |= 1 << x;
            flipped |= 1 << fx;
            inputs[next] = s.item;
            next += 1;
        }
        for r in &self.by_count[count] {
            let matches = if r.mask == 0 {
                shapeless(&r.ingredients, &inputs[..count])
            } else {
                (mask == r.mask && r.fits(&normal)) || (flipped == r.mask && r.fits(&mirror))
            };
            if matches {
                return r.result;
            }
        }
        Stack::default()
    }
}
impl Recipe {
    fn fits(&self, grid: &[Item; 9]) -> bool {
        let mut slots = self.mask;
        self.ingredients.iter().all(|choices| {
            let index = slots.trailing_zeros() as usize;
            slots &= slots - 1;
            choices.contains(&grid[index])
        })
    }
}

/// A tag and an exact ingredient can overlap. Use augmenting paths so a
/// broad tag never steals the only possible match for a narrower ingredient.
fn shapeless(ingredients: &[Ingredient], items: &[Item]) -> bool {
    fn assign(
        ingredient: usize,
        edges: &[u16; 9],
        owners: &mut [Option<usize>; 9],
        seen: &mut u16,
    ) -> bool {
        let mut choices = edges[ingredient];
        while choices != 0 {
            let i = choices.trailing_zeros() as usize;
            choices &= choices - 1;
            if *seen & (1 << i) != 0 {
                continue;
            }
            *seen |= 1 << i;
            let previous = owners[i];
            if previous.is_none_or(|old| assign(old, edges, owners, seen)) {
                owners[i] = Some(ingredient);
                return true;
            }
        }
        false
    }
    let mut edges = [0u16; 9];
    for (i, choices) in ingredients.iter().enumerate() {
        for (j, item) in items.iter().enumerate() {
            if choices.contains(item) {
                edges[i] |= 1 << j
            }
        }
        if edges[i] == 0 {
            return false;
        }
    }
    let mut owners = [None; 9];
    (0..ingredients.len()).all(|i| assign(i, &edges, &mut owners, &mut 0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use Item::{
        Air, Charcoal, Coal, Diamond, DiamondSword, IronIngot, OakPlanks, Stick, Stone, Torch,
    };
    use serde_json::json;
    #[test]
    fn installed_recipe_patterns_produce_their_declared_output() {
        let Some(book) = book() else { return };
        for r in book.by_count.iter().flatten() {
            let mut grid = [Stack::default(); 9];
            let cells = (0..9).filter(|i| r.mask == 0 || r.mask & (1 << i) != 0);
            for (slot, options) in cells.zip(&r.ingredients) {
                grid[slot] = Stack::new(options[0], 1);
            }
            assert_eq!(
                book.find(&grid),
                r.result,
                "recipe for {}",
                r.result.item.name()
            );
        }
    }

    fn stacks(items: &[Item]) -> Vec<Stack> {
        items.iter().map(|&i| Stack::new(i, 1)).collect()
    }

    #[test]
    fn shaped_requires_an_exact_offset_or_mirror() {
        let data = json!({"tags":{"wood":["minecraft:oak_planks"]},"recipes":{"toy":{
            "type":"minecraft:crafting_shaped","pattern":["A ","AB"],
            "key":{"A":"#minecraft:wood","B":"minecraft:diamond"},
            "result":{"id":"minecraft:diamond_sword"}
        }}});
        let b = Book::read(&data).unwrap();
        assert_eq!(
            b.find(&stacks(&[OakPlanks, Air, OakPlanks, Diamond])).item,
            DiamondSword
        );
        assert_eq!(
            b.find(&stacks(&[
                Air, Air, Air, Air, Air, OakPlanks, Air, Diamond, OakPlanks
            ]))
            .item,
            DiamondSword
        );
        assert!(
            b.find(&stacks(&[OakPlanks, Diamond, OakPlanks, Diamond]))
                .is_empty()
        );
        assert!(
            b.find(&stacks(&[
                OakPlanks, Air, Air, Air, Air, Air, OakPlanks, Diamond, Air
            ]))
            .is_empty()
        );
    }
    #[test]
    fn shapeless_reassigns_overlapping_tags_and_checks_multiplicity() {
        let b = Book::read(&json!({"tags":{"fuel":["coal","charcoal"]},"recipes":{
            "torch":{"type":"minecraft:crafting_shapeless",
            "ingredients":["#minecraft:fuel","coal",["stick","oak_planks"]],
            "result":{"id":"torch","count":4}}
        }}))
        .unwrap();
        let wanted = Stack::new(Torch, 4);
        assert_eq!(b.find(&stacks(&[Coal, Charcoal, Air, Stick])), wanted);
        assert_eq!(b.find(&stacks(&[OakPlanks, Coal, Air, Charcoal])), wanted);
        assert!(
            b.find(&stacks(&[Charcoal, Charcoal, Air, Stick]))
                .is_empty()
        );
        assert!(b.find(&stacks(&[Coal, Coal, Stone, Stick])).is_empty());
        assert!(b.find(&stacks(&[Coal, Stick, Air, Air])).is_empty());
    }
    #[test]
    fn unsupported_recipes_are_not_partially_interpreted() {
        let data = json!({"recipes":{
            "bad":{"type":"minecraft:crafting_shaped","pattern":["XX","X"],"key":{"X":"stick"},"result":{"id":"coal"}},
            "missing":{"type":"crafting_shapeless","ingredients":["#bad"],"result":{"id":"stone"}},
            "big":{"type":"crafting_shapeless","ingredients":["stick"],"result":{"id":"diamond_sword","count":2}},
            "empty":{"type":"crafting_shapeless","ingredients":[],"result":{"id":"stone"}},
            "smelt":{"type":"minecraft:smelting","ingredient":["stone","coal"],"result":{"id":"minecraft:iron_ingot"}}
        }});
        let b = Book::read(&data).unwrap();
        assert_eq!(b.rejected, 4);
        assert_eq!(b.furnace.get(&Stone), Some(&IronIngot));
        assert_eq!(b.furnace.get(&Coal), Some(&IronIngot));
        assert_eq!(b.smelting, 1);
    }
}

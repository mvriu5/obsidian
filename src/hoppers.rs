//! Hopper automation. Runs before container synchronization and player pickup
//! offers, on the same thread that owns the inventories.
use super::*;

const DELAY: u8 = 8;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Face {
    Top,
    Side,
}

fn output_allowed(source: &Contents, slot: usize) -> bool {
    match source.kind {
        Kind::Hopper => source.cooldown == 0,
        Kind::Chest => true,
        Kind::Furnace => slot == 2 || (slot == 1 && source.slots[1].item == Item::Bucket),
        Kind::Anvil => false,
    }
}

/// Transfer from a local stack into a real inventory. Never write into a
/// furnace result slot. The caller commits the exact difference at source.
fn insert(dst: &mut Contents, stack: &mut Stack, face: Face) -> u8 {
    let before = stack.count;
    for i in 0..dst.slots.len() {
        if stack.is_empty() {
            break;
        }
        match dst.kind {
            Kind::Furnace if i != usize::from(face == Face::Side) => continue,
            Kind::Anvil => break,
            _ => {}
        }
        if dst.accepts(i, stack.item) {
            transfer(stack, &mut dst.slots[i], u8::MAX);
        }
    }
    let accepted = before - stack.count;
    if accepted != 0 {
        dst.revision += 1;
    }
    accepted
}

fn move_one(src: &mut Contents, dst: &mut Contents, face: Face) -> bool {
    for i in 0..src.slots.len() {
        let stack = src.slots[i];
        if stack.is_empty() || !output_allowed(src, i) {
            continue;
        }
        let mut unit = Stack { count: 1, ..stack };
        if insert(dst, &mut unit, face) == 1 {
            split(&mut src.slots[i], 1);
            src.revision += 1;
            return true;
        }
    }
    false
}

fn kind(blocks: &Blocks, world: &str, pos: Cell) -> Option<Kind> {
    blocks
        .material(world, pos)
        .and_then(Kind::of)
        .filter(|k| *k != Kind::Anvil)
}

/// The current hopper has been taken out of the store for this operation.
/// Other containers remain in place. A double chest is two persistent halves.
fn push(
    hopper: &mut Contents,
    store: &mut Store,
    blocks: &Blocks,
    world: &str,
    from: Cell,
    to: Cell,
) -> bool {
    if from == to || hopper.slots.iter().all(|s| s.is_empty()) {
        return false;
    }
    let Some(target) = kind(blocks, world, to) else {
        return false;
    };
    let face = if to[1] < from[1] {
        Face::Top
    } else {
        Face::Side
    };
    for cell in halves(blocks, world, to, target) {
        let dst = store
            .0
            .entry((world.to_owned(), cell))
            .or_insert_with(|| Contents::new(target));
        if dst.kind != target {
            continue;
        }
        let empty = dst.kind == Kind::Hopper && dst.slots.iter().all(|s| s.is_empty());
        if move_one(hopper, dst, face) {
            // A newly received item cannot traverse a whole pipe in one tick.
            if empty {
                dst.cooldown = DELAY;
            }
            return true;
        }
    }
    false
}

fn halves(blocks: &Blocks, world: &str, cell: Cell, container: Kind) -> impl Iterator<Item = Cell> {
    let pair = if container == Kind::Chest {
        blocks.chest_pair(world, cell)
    } else {
        None
    };
    let [a, b] = pair.unwrap_or([cell, cell]);
    std::iter::once(a).chain((b != a).then_some(b))
}

fn pull(
    hopper: &mut Contents,
    store: &mut Store,
    blocks: &Blocks,
    world: &str,
    from: Cell,
) -> bool {
    let Some(source) = kind(blocks, world, from) else {
        return false;
    };
    for cell in halves(blocks, world, from, source) {
        let Some(src) = store.0.get_mut(&(world.to_owned(), cell)) else {
            continue;
        };
        if src.kind == source && move_one(src, hopper, Face::Top) {
            if source == Kind::Hopper {
                src.cooldown = DELAY;
            }
            return true;
        }
    }
    false
}

fn cycle(store: &mut Store, blocks: &Blocks, world: &str, pos: Cell) {
    let Some(to) = blocks.hopper_output(world, pos) else {
        return;
    };
    let key = (world.to_owned(), pos);
    if store
        .0
        .get(&key)
        .is_some_and(|h| h.kind != Kind::Hopper || h.cooldown > 0)
    {
        return;
    }
    let [x, y, z] = pos;
    let above = [x, y + 1, z];
    if !store.0.contains_key(&key)
        && !store.0.contains_key(&(world.to_owned(), above))
        && blocks.chest_pair(world, above).is_none()
    {
        return;
    }
    let saved = store.0.remove(&key);
    let existed = saved.is_some();
    let mut hopper = saved.unwrap_or_else(|| Contents::new(Kind::Hopper));
    let pushed = push(&mut hopper, store, blocks, world, pos, to);
    let pulled = pull(&mut hopper, store, blocks, world, above);
    if pushed || pulled {
        hopper.cooldown = DELAY;
    }
    if existed || pulled {
        store.0.insert(key, hopper);
    }
}

fn absorb(
    store: &mut Store,
    blocks: &Blocks,
    world: &str,
    [x, y, z]: Cell,
    mut stack: Stack,
) -> u8 {
    let hopper = [x, y - 1, z];
    if blocks.hopper_output(world, hopper).is_none() || blocks.solid(world, [x, y, z]) {
        return 0;
    }
    let dst = store
        .0
        .entry((world.to_owned(), hopper))
        .or_insert_with(|| Contents::new(Kind::Hopper));
    if dst.kind != Kind::Hopper || dst.cooldown > 0 {
        return 0;
    }
    let n = insert(dst, &mut stack, Face::Top);
    if n > 0 {
        dst.cooldown = DELAY;
    }
    n
}

pub(super) fn tick(_players: &mut [Player], rt: &mut Runtime) {
    // Decrement all clocks first, so iteration order cannot shorten cooldowns.
    for c in rt
        .containers
        .0
        .values_mut()
        .filter(|c| c.kind == Kind::Hopper)
    {
        c.cooldown = c.cooldown.saturating_sub(1);
    }
    if !rt.containers.0.is_empty() {
        for world in rt.worlds.names() {
            for pos in rt.blocks.hoppers(world) {
                cycle(&mut rt.containers, &rt.blocks, world, pos);
            }
        }
    }
    rt.events
        .extend(rt.projectiles.gather_drops(|world, cell, stack| {
            absorb(&mut rt.containers, &rt.blocks, world, cell, stack)
        }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocked_transfer_preserves_metadata_and_count() {
        let mut h = Contents::new(Kind::Hopper);
        let mut c = Contents::new(Kind::Chest);
        let label = Stack::new(Item::Stone, 5).with_name("test");
        h.slots[0] = label;
        c.slots.fill(Stack::new(Item::Stone, 64));
        c.slots[3].count = 59;
        assert!(!move_one(&mut h, &mut c, Face::Top));
        assert_eq!(h.slots[0], label);
        assert_eq!((h.revision, c.revision), (0, 0));
        c.slots[4] = Stack::default();
        assert!(move_one(&mut h, &mut c, Face::Top));
        assert_eq!(c.slots[4], Stack { count: 1, ..label });
        assert_eq!(h.slots[0], Stack { count: 4, ..label });
        assert_eq!((h.revision, c.revision), (1, 1));
    }
    #[test]
    fn furnace_sides_and_extraction() {
        let mut h = Contents::new(Kind::Hopper);
        let mut f = Contents::new(Kind::Furnace);
        h.slots[0] = Stack::new(Item::Coal, 1);
        h.slots[1] = Stack::new(Item::Sand, 1);
        assert!(move_one(&mut h, &mut f, Face::Top));
        assert_eq!(f.slots[0].item, Item::Sand);
        assert!(move_one(&mut h, &mut f, Face::Side));
        assert_eq!(f.slots[1].item, Item::Coal);
        assert!(!move_one(&mut f, &mut h, Face::Top));
        f.slots[2] = Stack::new(Item::Glass, 2);
        assert!(move_one(&mut f, &mut h, Face::Top));
        assert_eq!(f.slots[2].count, 1);
        assert_eq!(h.slots[0].item, Item::Glass);
        f.slots[1] = Stack::new(Item::Bucket, 1);
        assert!(move_one(&mut f, &mut h, Face::Top));
        assert_eq!(h.slots[1].item, Item::Bucket);
    }
    #[test]
    fn locked_hopper_rejects_drops_and_preserves_partial_capacity() {
        let mut b = Blocks::default();
        let h = ([0, 64, 0], crate::blocks::state_id("hopper").unwrap());
        let lock = (
            [1, 64, 0],
            crate::blocks::state_id("redstone_block").unwrap(),
        );
        b.restore("w", &[h, lock]).unwrap();
        let mut s = Store::default();
        let stack = Stack::new(Item::Stone, 5);
        assert_eq!(absorb(&mut s, &b, "w", [0, 65, 0], stack), 0);
        let mut c = Contents::new(Kind::Hopper);
        c.slots.fill(Stack::new(Item::Stone, 64));
        c.slots[2].count = 62;
        let key = ("w".to_string(), h.0);
        s.0.insert(key.clone(), c);
        b.restore("w", &[h]).unwrap();
        assert_eq!(absorb(&mut s, &b, "w", [0, 65, 0], stack), 2);
        assert_eq!(s.0[&key].slots[2].count, 64);
        assert_eq!(s.0[&key].revision, 1);
    }

    #[test]
    fn hopper_chain_and_drop_conservation() {
        let mut b = Blocks::default();
        let hopper = crate::blocks::state_id("hopper").unwrap();
        let chest = crate::blocks::state_id("chest").unwrap();
        b.restore(
            "w",
            &[
                ([0, 66, 0], hopper),
                ([0, 65, 0], hopper),
                ([0, 64, 0], chest),
            ],
        )
        .unwrap();
        let mut s = Store::default();
        let source = (String::from("w"), [0, 66, 0]);
        let sink = (String::from("w"), [0, 65, 0]);
        let drop = Stack::new(Item::Bread, 6);
        assert_eq!(absorb(&mut s, &b, "other", [0, 67, 0], drop), 0);
        assert_eq!(absorb(&mut s, &b, "w", [0, 67, 0], drop), 6);
        assert_eq!(absorb(&mut s, &b, "w", [0, 67, 0], drop), 0);
        cycle(&mut s, &b, "w", source.1);
        assert_eq!(s.0[&source].slots[0].count, 6);
        s.0.get_mut(&source).unwrap().cooldown = 0;
        cycle(&mut s, &b, "w", source.1);
        cycle(&mut s, &b, "w", sink.1);
        assert_eq!(s.0[&source].slots[0].count, 5);
        assert_eq!(s.0[&sink].slots[0].count, 1);
        assert_eq!(s.0[&sink].cooldown, DELAY);
        assert!(!s.0.contains_key(&("w".to_string(), [0, 64, 0])));
    }
}

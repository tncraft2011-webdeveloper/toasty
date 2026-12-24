//! Test ordering comparisons (`gt`, `ge`, `lt`, `le`) between tuples.
//!
//! A tuple comparison is lexicographic: the first field that differs decides.
//! Fields the database stores in another type, such as a `Timestamp` or `Uuid`
//! on SQLite, are compared in their stored form.

use crate::prelude::*;
use jiff::Timestamp;
use toasty::stmt::{Expr, IntoExpr};
use uuid::Uuid;

#[derive(Debug, toasty::Model)]
struct Item {
    #[key]
    id: Uuid,
    num: i64,
    created_at: Timestamp,
    maybe_at: Option<Timestamp>,
}

fn ts(second: i64) -> Timestamp {
    Timestamp::from_second(second).unwrap()
}

/// Items 1 to 4, where 2 and 3 tie on both `num` and `created_at`.
async fn setup(test: &mut Test) -> Result<toasty::Db> {
    let mut db = test.setup_db(models!(Item)).await;

    for (id, n) in [(1, 10), (2, 20), (3, 20), (4, 30)] {
        toasty::create!(Item {
            id: Uuid::from_u128(id),
            num: n,
            created_at: ts(n),
            maybe_at: ts(n),
        })
        .exec(&mut db)
        .await?;
    }

    Ok(db)
}

async fn ids(db: &mut toasty::Db, filter: Expr<bool>) -> Result<Vec<u128>> {
    let items = Item::filter(filter).exec(db).await?;
    let mut ids: Vec<_> = items.iter().map(|item| item.id.as_u128()).collect();
    ids.sort();
    Ok(ids)
}

/// Asserts the result of each operator for a key and a cursor equal to item 2.
macro_rules! assert_ordering {
    ($db:expr, $key:expr, $cursor:expr, gt: $gt:expr, ge: $ge:expr, lt: $lt:expr, le: $le:expr $(,)?) => {
        assert_eq!(ids($db, $key.into_expr().gt($cursor)).await?, $gt);
        assert_eq!(ids($db, $key.into_expr().ge($cursor)).await?, $ge);
        assert_eq!(ids($db, $key.into_expr().lt($cursor)).await?, $lt);
        assert_eq!(ids($db, $key.into_expr().le($cursor)).await?, $le);
    };
}

#[driver_test(requires(sql))]
pub async fn tuple_ordering_timestamp_and_uuid(test: &mut Test) -> Result<()> {
    let mut db = setup(test).await?;
    let fields = Item::fields();

    assert_ordering!(
        &mut db,
        (fields.created_at(), fields.id()),
        (ts(20), Uuid::from_u128(2)),
        gt: [3, 4],
        ge: [2, 3, 4],
        lt: [1],
        le: [1, 2],
    );

    Ok(())
}

#[driver_test(requires(sql))]
pub async fn tuple_ordering_integer_and_uuid(test: &mut Test) -> Result<()> {
    let mut db = setup(test).await?;
    let fields = Item::fields();

    assert_ordering!(
        &mut db,
        (fields.num(), fields.id()),
        (20_i64, Uuid::from_u128(2)),
        gt: [3, 4],
        ge: [2, 3, 4],
        lt: [1],
        le: [1, 2],
    );

    Ok(())
}

#[driver_test(requires(sql))]
pub async fn tuple_ordering_timestamp_and_integer(test: &mut Test) -> Result<()> {
    let mut db = setup(test).await?;
    let fields = Item::fields();

    assert_ordering!(
        &mut db,
        (fields.created_at(), fields.num()),
        (ts(20), 20_i64),
        gt: [4],
        ge: [2, 3, 4],
        lt: [1],
        le: [1, 2, 3],
    );

    Ok(())
}

/// The cursor may be on the left, and either side may be a tuple of fields.
#[driver_test(requires(sql))]
pub async fn tuple_ordering_operand_order(test: &mut Test) -> Result<()> {
    let mut db = setup(test).await?;
    let fields = Item::fields();
    let key = || (fields.created_at(), fields.id()).into_expr();

    let cursor: Expr<(Timestamp, Uuid)> = (ts(20), Uuid::from_u128(2)).into_expr();
    assert_eq!(ids(&mut db, cursor.lt(key())).await?, [3, 4]);

    assert_eq!(ids(&mut db, key().gt(key())).await?, [0_u128; 0]);
    assert_eq!(ids(&mut db, key().ge(key())).await?, [1, 2, 3, 4]);

    Ok(())
}

/// A null field leaves the comparison undecided, unless an earlier field
/// already differs.
#[driver_test(requires(sql))]
pub async fn tuple_ordering_with_null(test: &mut Test) -> Result<()> {
    let mut db = setup(test).await?;
    let fields = Item::fields();
    let key = || (fields.num(), fields.maybe_at()).into_expr();
    let none = None::<Timestamp>;

    assert_eq!(ids(&mut db, key().gt((20_i64, none))).await?, [4]);
    assert_eq!(ids(&mut db, key().le((20_i64, none))).await?, [1]);
    assert_eq!(
        ids(&mut db, key().gt((20_i64, Some(ts(19))))).await?,
        [2, 3, 4]
    );

    Ok(())
}

/// Nested tuples and embedded newtypes compare field by field too.
#[driver_test(requires(sql))]
pub async fn tuple_ordering_nested(test: &mut Test) -> Result<()> {
    #[derive(Debug, toasty::Embed)]
    struct At(Timestamp);

    #[derive(Debug, toasty::Model)]
    struct Event {
        #[key]
        id: Uuid,
        at: At,
    }

    let mut db = test.setup_db(models!(Event)).await;
    for (id, second) in [(1, 10), (2, 20), (3, 20)] {
        toasty::create!(Event {
            id: Uuid::from_u128(id),
            at: At(ts(second)),
        })
        .exec(&mut db)
        .await?;
    }

    let fields = Event::fields();
    let events = Event::filter(
        (fields.at(), fields.id())
            .into_expr()
            .gt((At(ts(20)), Uuid::from_u128(2))),
    )
    .exec(&mut db)
    .await?;

    assert_eq!(events.len(), 1);
    assert_eq!(events[0].id, Uuid::from_u128(3));

    Ok(())
}

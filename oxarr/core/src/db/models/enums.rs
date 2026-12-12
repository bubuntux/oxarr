use oxarr_types::{EntityKind, LibraryKind};
use sea_orm::entity::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(
    rs_type = "String",
    db_type = "String(StringLen::None)",
    rename_all = "snake_case"
)]
pub enum DbEntityKind {
    Movie,
    Collection,
    Series,
}

impl From<EntityKind> for DbEntityKind {
    fn from(kind: EntityKind) -> Self {
        match kind {
            EntityKind::Movie => Self::Movie,
            EntityKind::Collection => Self::Collection,
            EntityKind::Series => Self::Series,
        }
    }
}

impl From<DbEntityKind> for EntityKind {
    fn from(db: DbEntityKind) -> Self {
        match db {
            DbEntityKind::Movie => Self::Movie,
            DbEntityKind::Collection => Self::Collection,
            DbEntityKind::Series => Self::Series,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(
    rs_type = "String",
    db_type = "String(StringLen::None)",
    rename_all = "snake_case"
)]
pub enum DbLibraryKind {
    Movie,
    Series,
}

impl From<LibraryKind> for DbLibraryKind {
    fn from(kind: LibraryKind) -> Self {
        match kind {
            LibraryKind::Movie => Self::Movie,
            LibraryKind::Series => Self::Series,
        }
    }
}

impl From<DbLibraryKind> for LibraryKind {
    fn from(db: DbLibraryKind) -> Self {
        match db {
            DbLibraryKind::Movie => Self::Movie,
            DbLibraryKind::Series => Self::Series,
        }
    }
}

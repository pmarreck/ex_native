use self::ets::{NewTable, TableHandle, TableKeyOrder, Tables};
pub use self::ets::{Protection, TableError, TableKind};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TableIdentifier {
    Reference(ActorReference),
    Named(&'static str),
}

pub struct TableOptions {
    pub keypos: usize,
    pub named: bool,
    pub kind: TableKind,
    pub protection: Protection,
}

pub struct TableObject<M> {
    identity: Vec<u8>,
    value: M,
}

impl<M> TableObject<M> {
    pub fn new(identity: Vec<u8>, value: M) -> Self {
        Self { identity, value }
    }
}

impl<M> PartialEq for TableObject<M> {
    fn eq(&self, other: &Self) -> bool {
        self.identity == other.identity
    }
}

struct TableKey {
    bytes: Vec<u8>,
    ordered: Option<TableKeyOrder>,
}

impl TableKey {
    fn new(bytes: Vec<u8>, kind: TableKind) -> Self {
        let ordered = match kind {
            TableKind::OrderedSet(order) => Some(order),
            _ => None,
        };
        Self { bytes, ordered }
    }
}

impl PartialEq for TableKey {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for TableKey {}

impl PartialOrd for TableKey {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for TableKey {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        // Keys only meet inside a single table and always use its comparator.
        match (self.ordered, other.ordered) {
            (Some(order), Some(_)) => order(&self.bytes, &other.bytes),
            (None, None) => self.bytes.cmp(&other.bytes),
            _ => self.ordered.is_some().cmp(&other.ordered.is_some()),
        }
    }
}

type ActorTables = Tables<TableKey, TableObject<EtsValue>>;

impl TableIdentifier {
    fn handle(self, runtime: u64) -> Result<TableHandle, TableError> {
        match self {
            Self::Reference(reference) if reference.runtime == runtime => {
                Ok(TableHandle::Reference(reference.value))
            }
            Self::Reference(_) => Err(TableError::UnknownTable),
            Self::Named(name) => Ok(TableHandle::Named(name)),
        }
    }
}

impl<M, R: ExitReason, D: Default> Actor<M, R, D> {
    pub fn create_table(
        &self,
        name: &'static str,
        options: TableOptions,
    ) -> Result<TableIdentifier, TableError> {
        let reference = self.make_ref().map_err(|_| TableError::SystemLimit)?;
        let handle = self.system.tasks.lock().unwrap().tables.create(NewTable {
            identity: reference.value,
            owner: self.pid().process,
            name,
            named: options.named,
            kind: options.kind,
            keypos: options.keypos,
            protection: options.protection,
        });
        handle.map(|handle| match handle {
            TableHandle::Reference(_) => TableIdentifier::Reference(reference),
            TableHandle::Named(name) => TableIdentifier::Named(name),
        })
    }

    pub fn insert_table(
        &self,
        table: TableIdentifier,
        rows: Vec<TableObject<EtsValue>>,
        field: fn(&[u8], usize) -> Option<&[u8]>,
        new_keys: bool,
    ) -> Result<bool, TableError> {
        let handle = table.handle(self.system.identity)?;
        let mut tasks = self.system.tasks.lock().unwrap();
        let table = tasks.tables.write(handle, self.pid().process)?;
        let kind = table.kind();
        // Resolve every key under the write lock before mutating the table.
        // A short tuple invalidates the entire list, including earlier rows.
        let rows = rows
            .into_iter()
            .map(|row| {
                let key = field(&row.identity, table.keypos).ok_or(TableError::InvalidObject)?;
                Ok((TableKey::new(key.to_vec(), kind), row))
            })
            .collect::<Result<Vec<_>, TableError>>()?;
        if new_keys {
            return Ok(table.insert_new(rows));
        }
        for (key, object) in rows {
            table.insert(key, object);
        }
        Ok(true)
    }

    pub fn lookup_table(
        &self,
        table: TableIdentifier,
        key: Vec<u8>,
    ) -> Result<Vec<EtsValue>, TableError> {
        self.lookup_with_kind(table, key).map(|(_, values)| values)
    }

    pub fn lookup_with_kind(
        &self,
        table: TableIdentifier,
        key: Vec<u8>,
    ) -> Result<(TableKind, Vec<EtsValue>), TableError> {
        let handle = table.handle(self.system.identity)?;
        let tasks = self.system.tasks.lock().unwrap();
        let table = tasks.tables.read(handle, self.pid().process)?;
        let kind = table.kind();
        let rows = table
            .lookup(&TableKey::new(key, kind))
            .iter()
            .map(|row| row.value.clone())
            .collect();
        Ok((kind, rows))
    }

    pub fn take_table(
        &self,
        table: TableIdentifier,
        key: Vec<u8>,
    ) -> Result<Vec<EtsValue>, TableError> {
        let handle = table.handle(self.system.identity)?;
        let rows = {
            let mut tasks = self.system.tasks.lock().unwrap();
            let table = tasks.tables.write(handle, self.pid().process)?;
            table.take(&TableKey::new(key, table.kind()))
        };
        Ok(rows.into_iter().map(|row| row.value).collect())
    }

    pub fn member_table(&self, table: TableIdentifier, key: Vec<u8>) -> Result<bool, TableError> {
        let handle = table.handle(self.system.identity)?;
        let tasks = self.system.tasks.lock().unwrap();
        let table = tasks.tables.read(handle, self.pid().process)?;
        Ok(!table.lookup(&TableKey::new(key, table.kind())).is_empty())
    }

    pub fn delete_table(&self, table: TableIdentifier) -> Result<(), TableError> {
        let handle = table.handle(self.system.identity)?;
        // Remove the table atomically but release its rows outside the scheduler lock.
        let removed = self.system.tasks.lock().unwrap().tables.delete(handle, self.pid().process)?;
        drop(removed);
        Ok(())
    }

    pub fn delete_table_key(&self, table: TableIdentifier, key: Vec<u8>) -> Result<(), TableError> {
        self.take_table(table, key).map(drop)
    }

    pub fn delete_table_object(
        &self,
        table: TableIdentifier,
        field: fn(&[u8], usize) -> Option<&[u8]>,
        object: &[u8],
    ) -> Result<(), TableError> {
        let handle = table.handle(self.system.identity)?;
        let mut tasks = self.system.tasks.lock().unwrap();
        let table = tasks.tables.write(handle, self.pid().process)?;
        let key = field(object, table.keypos).ok_or(TableError::InvalidObject)?;
        table.delete_matching(&TableKey::new(key.to_vec(), table.kind()), |row| {
            row.identity == object
        });
        Ok(())
    }

    pub fn match_delete_table<S, E>(
        &self,
        table: TableIdentifier,
        prepare: impl FnOnce() -> Result<S, E>,
        matches: impl Fn(&S, &[u8]) -> bool,
    ) -> Result<Result<usize, E>, TableError> {
        let handle = table.handle(self.system.identity)?;
        let mut tasks = self.system.tasks.lock().unwrap();
        let table = tasks.tables.write(handle, self.pid().process)?;
        Ok(prepare().map(|spec| table.delete_matches(|row| matches(&spec, &row.identity))))
    }

    pub fn count_table_matches<S, E>(
        &self,
        table: TableIdentifier,
        prepare: impl FnOnce() -> Result<S, E>,
        matches: impl Fn(&S, &[u8]) -> bool,
    ) -> Result<Result<usize, E>, TableError> {
        let handle = table.handle(self.system.identity)?;
        let tasks = self.system.tasks.lock().unwrap();
        let table = tasks.tables.read(handle, self.pid().process)?;
        Ok(prepare().map(|spec| {
            table
                .objects()
                .filter(|row| matches(&spec, &row.identity))
                .count()
        }))
    }

    pub fn select_table<S, T, E>(
        &self,
        table: TableIdentifier,
        prepare: impl FnOnce() -> Result<S, E>,
        select: impl Fn(&S, &[u8], &EtsValue) -> Option<T>,
    ) -> Result<Result<Vec<T>, E>, TableError> {
        let handle = table.handle(self.system.identity)?;
        let tasks = self.system.tasks.lock().unwrap();
        let table = tasks.tables.read(handle, self.pid().process)?;
        Ok(prepare().map(|spec| {
            table
                .objects()
                .filter_map(|row| select(&spec, &row.identity, &row.value))
                .collect()
        }))
    }

    pub fn table_info(&self, table: TableIdentifier) -> Option<(ActorId, usize, usize, &'static str)> {
        let handle = table.handle(self.system.identity).ok()?;
        let tasks = self.system.tasks.lock().unwrap();
        let (owner, size, keypos, name) = tasks.tables.info(handle)?;
        Some((
            ActorId {
                runtime: self.system.identity,
                process: owner,
            },
            size,
            keypos,
            name,
        ))
    }
}

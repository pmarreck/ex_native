use super::FunctionClauseInfo;

static GET: FunctionClauseInfo = FunctionClauseInfo {
    module: "prim_inet",
    name: "getstat",
    arity: 2,
    formatted: ":prim_inet.getstat/2",
};
static ENCODE: FunctionClauseInfo = FunctionClauseInfo {
    module: "prim_inet",
    name: "enc_stats",
    arity: 1,
    formatted: ":prim_inet.enc_stats/1",
};

#[derive(Clone, Copy)]
pub enum Statistic {
    ReceivedBytes,
    ReceivedCount,
    ReceivedLargest,
    ReceivedAverage,
    ReceivedDeviation,
    SentBytes,
    SentCount,
    SentLargest,
    SentAverage,
    Unsent,
}

impl Statistic {
    /// All of them, in the order in which OTP reports them.
    pub const ALL: [Self; 10] = [
        Self::ReceivedBytes,
        Self::ReceivedCount,
        Self::ReceivedLargest,
        Self::ReceivedAverage,
        Self::ReceivedDeviation,
        Self::SentBytes,
        Self::SentCount,
        Self::SentLargest,
        Self::SentAverage,
        Self::Unsent,
    ];

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|found| found.atom() == name)
    }

    fn atom(self) -> &'static str {
        match self {
            Self::ReceivedBytes => "recv_oct",
            Self::ReceivedCount => "recv_cnt",
            Self::ReceivedLargest => "recv_max",
            Self::ReceivedAverage => "recv_avg",
            Self::ReceivedDeviation => "recv_dvi",
            Self::SentBytes => "send_oct",
            Self::SentCount => "send_cnt",
            Self::SentLargest => "send_max",
            Self::SentAverage => "send_avg",
            Self::Unsent => "send_pend",
        }
    }

    /// OTP reports 64 bits of a number of bytes, and 32 of any other value.
    fn of(self, traffic: &Traffic) -> i64 {
        let value = match self {
            Self::ReceivedBytes => return traffic.received.bytes.cast_signed(),
            Self::SentBytes => return traffic.sent.bytes.cast_signed(),
            Self::ReceivedCount => traffic.received.count,
            Self::ReceivedLargest => traffic.received.largest as u64,
            Self::ReceivedAverage => traffic.received.average as u64,
            Self::ReceivedDeviation => traffic.deviation.abs() as u64,
            Self::SentCount => traffic.sent.count,
            Self::SentLargest => traffic.sent.largest as u64,
            Self::SentAverage => traffic.sent.average as u64,
            Self::Unsent => traffic.unsent as u64,
        };
        i64::from(value as u32)
    }
}

/// The names in a term, given its items and whether it is a proper list of
/// them, or None if one names nothing. OTP has no clause for a term that is no
/// list, nor for the end of an improper one, unless it finds a bad name first.
pub fn statistic_names(
    (items, is_proper): (Vec<Option<Statistic>>, bool),
) -> Result<Option<Vec<Statistic>>, &'static FunctionClauseInfo> {
    if items.is_empty() && !is_proper {
        return Err(&GET);
    }
    let names = items.into_iter().collect::<Option<_>>();
    if names.is_some() && !is_proper {
        return Err(&ENCODE);
    }
    Ok(names)
}

/// The statistics of an open socket in the order of their names. A connection
/// that has ended still has them.
pub fn statistics(
    socket: &impl OwnedSocket,
    names: Option<&[Statistic]>,
) -> Result<Vec<(&'static str, i64)>, &'static str> {
    let names = names.filter(|_| !socket.is_closed()).ok_or("einval")?;
    let traffic = socket
        .traffic()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    Ok(names
        .iter()
        .map(|name| (name.atom(), name.of(&traffic)))
        .collect())
}

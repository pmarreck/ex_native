enum State {
    Listening(Arc<TcpListener>),
    Connected(Arc<Connection>),
    /// The connection has ended, and the program has yet to close the socket.
    Disconnected {
        /// Whether the next read reports the end.
        read_closed: bool,
        /// Whether the next send does.
        write_closed: bool,
        /// Whether they report a reset instead, which the program asked for.
        reset: bool,
    },
    Closed,
}

#[derive(Clone, Copy)]
enum Operation {
    Accept,
    Read,
    Write,
    Shutdown,
    Port,
}

/// Whose next call reports the end of a connection that could not send. If a
/// read has found the end already, the next send does in any case.
#[derive(Clone, Copy, PartialEq)]
enum Told {
    Nobody,
    Reader,
    ReaderAndSender,
}

impl State {
    fn is_live(&self) -> bool {
        matches!(self, Self::Listening(_) | Self::Connected(_))
    }

    fn error(&mut self, operation: Operation) -> Option<TcpError> {
        use Operation::{Accept, Port, Read, Shutdown, Write};
        match (self, operation) {
            (Self::Listening(_), Accept | Port)
            | (Self::Connected(_), Port | Read | Write | Shutdown) => None,
            (Self::Listening(_), Read | Write | Shutdown) => Some(TcpError::NotConnected),
            (Self::Connected(_), Accept) | (Self::Closed, Port) => Some(TcpError::Invalid),
            (Self::Disconnected { .. }, Port) => Some(TcpError::BadFileDescriptor),
            (Self::Disconnected { .. }, Accept) => Some(TcpError::Invalid),
            (
                Self::Disconnected {
                    read_closed,
                    write_closed,
                    reset,
                },
                Read,
            ) if *read_closed => {
                *read_closed = false;
                *write_closed = false;
                Some(if mem::take(reset) {
                    TcpError::ConnectionReset
                } else {
                    TcpError::Closed
                })
            }
            (
                Self::Disconnected {
                    write_closed,
                    reset,
                    ..
                },
                Write,
            ) if *write_closed => {
                *write_closed = false;
                // The next read reports it too.
                Some(if *reset {
                    TcpError::ConnectionReset
                } else {
                    TcpError::Closed
                })
            }
            (Self::Disconnected { .. }, Read | Write | Shutdown) => Some(TcpError::NotConnected),
            (Self::Closed, Accept | Read | Write | Shutdown) => Some(TcpError::Closed),
        }
    }
}

impl TcpSocket {
    /// An error of the system as the program sees it. Unless it asked for more,
    /// a reset is the end of the connection like any other.
    fn shown(&self, error: io::Error) -> TcpError {
        match TcpError::from(error) {
            TcpError::ConnectionReset
            | TcpError::ConnectionAborted
            | TcpError::NotConnected
            | TcpError::Closed => {
                if lock(&self.0.options).show_reset {
                    TcpError::ConnectionReset
                } else {
                    TcpError::Closed
                }
            }
            error => error,
        }
    }

    /// Reads from a connection once if the socket is active, or if it is
    /// passive, as the caller expects. Returns None if it is not.
    fn read_once(
        &self,
        connection: &Connection,
        is_active: bool,
        refusal: Refusal,
    ) -> io::Result<Option<Found>> {
        let mut reader = lock(&connection.reader);
        let options = *lock(&self.0.options);
        if options.is_active() != is_active {
            return Ok(None);
        }
        let room = reader.room;
        reader.want(0, options.buffer());
        let found = reader.next(&connection.stream, &options.rules, refusal);
        // OTP makes the buffer of an active socket only once something arrives,
        // as large as the program wants it by then.
        if refusal == Refusal::WithMore
            && matches!(&found, Err(error) if error.kind() == ErrorKind::WouldBlock)
        {
            reader.room = room;
        }
        found.map(Some)
    }

    /// Drops what the program has not read when a read finds the end of the
    /// connection or an error, and returns that as the program sees it. The end
    /// stays, while the system reports an error only once.
    fn finish_reads(&self, connection: &Connection, end: ReadEnd) -> TcpError {
        let error = match end {
            ReadEnd::Closed => {
                // Synchronize with any concurrent write syscall that may have
                // consumed the kernel's SO_ERROR reset right before read() saw EOF.
                if lock(&connection.outgoing).write_reset && lock(&self.0.options).show_reset {
                    TcpError::ConnectionReset
                } else {
                    TcpError::Closed
                }
            }
            ReadEnd::TooLong => TcpError::MessageSize,
            ReadEnd::Failed(error) => self.shown(error),
        };
        *lock(&connection.reader) = ReadState {
            eof: error == TcpError::Closed,
            ..ReadState::default()
        };
        if error == TcpError::Closed {
            connection.finished.store(true, Ordering::Relaxed);
        }
        error
    }

    /// Ends a read of a passive socket, and with it the connection unless the
    /// program set :exit_on_close to false.
    fn end_reads(&self, connection: &Connection, end: ReadEnd) -> TcpError {
        let error = self.finish_reads(connection, end);
        if !lock(&self.0.options).exit_on_close {
            return error;
        }
        let next = State::Disconnected {
            read_closed: false,
            write_closed: connection.finished.load(Ordering::Relaxed),
            reset: false,
        };
        self.detach(next, Operation::Read).err().unwrap_or(error)
    }

    /// Ends a connection that cannot send, and returns the error for the send.
    fn end_writes(&self, connection: &Connection, error: TcpError, told: Told) -> TcpError {
        let write_closed = connection.finished.load(Ordering::Relaxed);
        // It cannot become active before it has ended.
        #[cfg(feature = "active-sockets")]
        let mut delivery = lock(&self.0.delivery);
        #[cfg(feature = "active-sockets")]
        if lock(&self.0.options).is_active() {
            let next = State::Disconnected {
                read_closed: false,
                write_closed,
                reset: false,
            };
            self.end_active(&mut delivery, error, Some(next));
            return error;
        }
        let next = State::Disconnected {
            read_closed: told != Told::Nobody,
            write_closed: write_closed || told == Told::ReaderAndSender,
            reset: error == TcpError::ConnectionReset,
        };
        self.detach(next, Operation::Write).err().unwrap_or(error)
    }

    /// Changes the state of an open socket, or returns the error of a closed one
    /// for the operation.
    fn detach(&self, next: State, operation: Operation) -> Result<(), TcpError> {
        self.detach_with(next, operation, Connection::abandon)
    }

    /// The same, with what becomes of a connection that was there.
    fn detach_with(
        &self,
        next: State,
        operation: Operation,
        end: fn(&Connection),
    ) -> Result<(), TcpError> {
        let previous = {
            let mut state = lock(&self.0.state);
            if matches!(*state, State::Closed) {
                return Err(TcpError::Closed);
            }
            if state.is_live() || matches!(next, State::Closed) {
                mem::replace(&mut *state, next)
            } else {
                return Err(state.error(operation).unwrap_or(TcpError::Io));
            }
        };
        if let State::Connected(connection) = previous {
            end(&connection);
            lock(&self.0.traffic).set_unsent(0);
        }
        self.0.detached.notify_waiters();
        Ok(())
    }

    async fn while_open<T>(
        &self,
        operation: Operation,
        work: impl Future<Output = Result<T, TcpError>>,
    ) -> Result<T, TcpError> {
        let mut detached = pin!(self.0.detached.notified());
        let mut work = pin!(work);
        poll_fn(|context| {
            // Register before checking the state so close cannot happen in
            // between an open-state check and registration of this waker.
            let _ = detached.as_mut().poll(context);
            if let Some(error) = lock(&self.0.state).error(operation) {
                return Poll::Ready(Err(error));
            }
            work.as_mut().poll(context)
        })
        .await
    }
}

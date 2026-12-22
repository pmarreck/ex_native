impl TcpSocket {
    /// Connects to the first of a host's addresses that takes the connection.
    /// The timeout has run since `started`, when the program asked for the
    /// host. As in OTP, it ends the search and so does an invalid address.
    pub async fn connect_host(
        addresses: Vec<std::net::IpAddr>,
        port: u16,
        given: GivenOptions<'_>,
        timeout: Option<Duration>,
        started: std::time::Instant,
    ) -> Result<Self, TcpError> {
        let mut result = Err(TcpError::Invalid);
        for address in addresses {
            let left = timeout.map(|timeout| timeout.saturating_sub(started.elapsed()));
            result = Self::connect((address, port).into(), given, left).await;
            if matches!(result, Ok(_) | Err(TcpError::Invalid | TcpError::Timeout)) {
                break;
            }
        }
        result
    }
}

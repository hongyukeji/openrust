use std::any::Any;

use sqlx::Database;

use super::connection::{Lease, PhysicalConnection};

pub(super) fn host_port_endpoint(host: &str, port: u16) -> String {
    if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    }
}

impl PhysicalConnection {
    pub(super) fn sqlx_lease<DB: Database>(&mut self) -> Option<&mut Lease<DB>> {
        let lease: &mut dyn Any = match self {
            Self::Mysql(lease) => lease,
            Self::Postgres(lease) => lease,
            Self::NativeSqlite(_)
            | Self::NativePostgres(_)
            | Self::NativeMysql(_)
            | Self::SqlServer(_) => return None,
        };
        lease.downcast_mut()
    }
}

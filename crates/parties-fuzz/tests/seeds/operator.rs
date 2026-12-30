//! What an operator writes: the configuration of a server, the files and
//! values of `partiesctl`, and a request for the metrics.

use super::{Seeds, key, text};

pub fn all() -> [(&'static str, Seeds); 4] {
    [
        ("server_config", configurations()),
        ("metrics_request", requests()),
        ("operator_files", operator_files()),
        ("operator_values", operator_values()),
    ]
}

fn configurations() -> Seeds {
    text(&[
        include_str!("../../../../packaging/server/server.toml"),
        "[listen]\naddresses = [\"127.0.0.1\", \"::1\"]\nport = 7800\n\
         [public]\naddress = \"party.example.org\"\nport = 7801\n\
         [storage]\ndata_dir = \"data\"\n\
         [log]\nlevel = \"info\"\nformat = \"json\"\n\
         [ceilings]\nmax_connections = 100\nmax_unauthenticated = 20\nmax_file_storage_gb = 5\n\
         [transport]\ncongestion = \"bbr\"\n\
         [backup]\ninterval_hours = 24\nkeep = 7\n\
         [metrics]\nlisten = \"127.0.0.1:9187\"\nallow_remote = false\n\
         [plugins]\nenabled = true\nmemory_mb = 512\ndisk_mb = 2048\nopen_files = 300\n\
         in_mbit = 64\nout_mbit = 16\nprocessor_percent = 150\n\
         allow_addresses = [\"192.0.2.10:8080\", \"[2001:db8::1]:443\"]\nlisten_ports = [9000]\n",
        "\0PARTIES_PORT=7900\nPARTIES_LOG_LEVEL=debug",
    ])
}

fn requests() -> Seeds {
    text(&[
        "GET /metrics HTTP/1.1\r\nHost: localhost\r\n\r\n",
        "GET /health?x=1 HTTP/1.0\r\n\r\n",
        "POST / HTTP/1.1\r\n\r\n",
    ])
}

fn operator_files() -> Seeds {
    text(&[
        &format!(
            "# servers\nparty.example.org:7800 {}\n[2001:db8::1]:9000 {}\n",
            key(1),
            key(2)
        ),
        &format!(
            "address = 127.0.0.1:7800\nserver_key = {}\ntoken = {}\n",
            key(1),
            "ab".repeat(32)
        ),
    ])
}

fn operator_values() -> Seeds {
    text(&[
        "1h30m",
        "7d",
        "2026-12-22T10:30:00Z",
        "2024-02-29",
        "max_upload_size=50",
        "max_upload_size=none",
        "party.example.org:7800",
        "[::1]:7800",
        "ViewChannel,Connect",
        "none",
        "@everyone",
        "#ff8800",
        "user:5",
        "member_kicked",
    ])
}

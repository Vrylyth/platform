use platform_security::{GrpcSeal, PayloadCipher, SealedGrpc, Tls};
use tonic::transport::{Channel, Endpoint, Error};
use tower::ServiceBuilder;

use crate::constants::UPSTREAM_TIMEOUT;

pub type SealedChannel = SealedGrpc<Channel>;

pub fn channel(url: &str, tls: &Tls, cipher: &PayloadCipher) -> Result<SealedChannel, Error> {
    let channel = Endpoint::from_shared(url.to_owned())?
        .timeout(UPSTREAM_TIMEOUT)
        .tls_config(tls.grpc_client())?
        .connect_lazy();
    Ok(ServiceBuilder::new()
        .layer(GrpcSeal::client(cipher.clone()))
        .service(channel))
}

#[macro_export]
macro_rules! upstreams {
    ($($name:ident: $client:ident),+ $(,)?) => {
        $crate::config! {
            pub struct UpstreamUrls { $($name),+ }
        }

        #[derive(Clone, ::axum::extract::FromRef)]
        pub struct Upstreams {
            $(pub $name: $client<$crate::SealedChannel>),+
        }

        impl Upstreams {
            pub fn connect(
                urls: &UpstreamUrls,
                tls: &::platform_security::Tls,
                cipher: &::platform_security::PayloadCipher,
            ) -> ::anyhow::Result<Self> {
                Ok(Self {
                    $($name: $client::new(::anyhow::Context::with_context(
                        $crate::channel(&urls.$name, tls, cipher),
                        || ::std::format!("upstream {}", ::std::stringify!($name)),
                    )?)),+
                })
            }
        }
    };
}

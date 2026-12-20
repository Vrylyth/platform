mod constants;
mod grpc;
#[cfg(feature = "proxmox")]
mod proxmox;
mod resources;
mod route;

use proc_macro::TokenStream;

#[proc_macro_attribute]
pub fn route(args: TokenStream, item: TokenStream) -> TokenStream {
    route::expand(args.into(), item.into())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

#[proc_macro]
pub fn resources(input: TokenStream) -> TokenStream {
    let dir = proc_macro::Span::call_site()
        .local_file()
        .and_then(|file| file.parent().map(ToOwned::to_owned));
    resources::expand(input.into(), dir)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

#[cfg(feature = "proxmox")]
#[proc_macro_attribute]
pub fn proxmox(args: TokenStream, item: TokenStream) -> TokenStream {
    proxmox::expand(args.into(), item.into())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

#[proc_macro_attribute]
pub fn grpc(args: TokenStream, item: TokenStream) -> TokenStream {
    grpc::expand(args.into(), item.into())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

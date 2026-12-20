use std::{fs, path::PathBuf};

use proc_macro2::TokenStream;
use quote::quote;
use syn::{
    Ident, Item, LitStr, Token,
    parse::{Parse, ParseStream},
    punctuated::Punctuated,
};

use crate::route::Route;

struct Resource {
    prefix: LitStr,
    module: Ident,
}

impl Parse for Resource {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let prefix = input.parse()?;
        input.parse::<Token![=>]>()?;
        let module = input.parse()?;
        Ok(Self { prefix, module })
    }
}

pub fn expand(input: TokenStream, dir: Option<PathBuf>) -> syn::Result<TokenStream> {
    let resources =
        syn::parse::Parser::parse2(Punctuated::<Resource, Token![,]>::parse_terminated, input)?;
    let dir = dir.ok_or_else(|| {
        syn::Error::new(
            proc_macro2::Span::call_site(),
            "cannot locate the directory of the file resources! is called from",
        )
    })?;

    let mut sources = Vec::new();
    let mut nests = Vec::new();
    for Resource { prefix, module } in &resources {
        let file = format!("{module}.rs");
        let source = fs::read_to_string(dir.join(&file)).map_err(|error| {
            syn::Error::new(module.span(), format!("cannot read {file}: {error}"))
        })?;
        let routes = routes_in(&syn::parse_file(&source)?)?.into_iter().map(
            |(Route { method, path }, handler)| {
                quote! { .route(#path, ::axum::routing::#method(#module::#handler)) }
            },
        );
        sources.push(quote! { const _: &str = include_str!(#file); });
        nests.push(quote! { .nest(#prefix, ::axum::Router::new() #(#routes)*) });
    }

    Ok(quote! {
        #(#sources)*

        pub fn router(upstreams: crate::Upstreams) -> ::axum::Router {
            ::axum::Router::new()
                #(#nests)*
                .with_state(upstreams)
        }
    })
}

fn routes_in(file: &syn::File) -> syn::Result<Vec<(Route, Ident)>> {
    let mut routes = Vec::new();
    for item in &file.items {
        let Item::Fn(handler) = item else { continue };
        for attribute in &handler.attrs {
            if attribute.path().is_ident("route") {
                routes.push((attribute.parse_args()?, handler.sig.ident.clone()));
            }
        }
    }
    Ok(routes)
}

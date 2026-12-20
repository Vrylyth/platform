use proc_macro2::TokenStream;
use quote::quote;
use syn::{
    Ident, ItemFn, LitStr,
    parse::{Parse, ParseStream},
};

use crate::constants::ROUTE_METHODS;

pub struct Route {
    pub method: Ident,
    pub path: LitStr,
}

impl Parse for Route {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let method: Ident = input.parse()?;
        if !ROUTE_METHODS.contains(&method.to_string().as_str()) {
            return Err(syn::Error::new(
                method.span(),
                format!(
                    "unknown HTTP method, expected one of {}",
                    ROUTE_METHODS.join(", ")
                ),
            ));
        }
        let path: LitStr = input.parse()?;
        if !path.value().starts_with('/') {
            return Err(syn::Error::new(path.span(), "route path must start with /"));
        }
        Ok(Self { method, path })
    }
}

pub fn expand(args: TokenStream, item: TokenStream) -> syn::Result<TokenStream> {
    syn::parse2::<Route>(args)?;
    let handler: ItemFn = syn::parse2(item)?;
    if handler.sig.asyncness.is_none() {
        return Err(syn::Error::new_spanned(
            handler.sig.fn_token,
            "a route handler must be async",
        ));
    }
    Ok(quote! {
        #[allow(clippy::unused_async)]
        #handler
    })
}

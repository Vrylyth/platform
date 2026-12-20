use crate::constants::ROUTE_METHODS;
use proc_macro2::TokenStream;
use quote::quote;
use syn::{
    Field, Ident, ItemFn, LitStr, Stmt, Token, Type, braced,
    ext::IdentExt,
    parse::{Parse, ParseStream},
    punctuated::Punctuated,
};

struct Endpoint {
    name: Ident,
    fields: Option<Punctuated<Field, Token![,]>>,
    method: Ident,
    path: LitStr,
    response: Type,
}

impl Parse for Endpoint {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let name = input.parse()?;
        let fields = if input.peek(syn::token::Brace) {
            let content;
            braced!(content in input);
            Some(content.parse_terminated(Field::parse_named, Token![,])?)
        } else {
            None
        };
        input.parse::<Token![,]>()?;
        let method: Ident = input.parse()?;
        if !ROUTE_METHODS.contains(&method.to_string().as_str()) {
            return Err(syn::Error::new(
                method.span(),
                format!(
                    "unknown Proxmox method, expected one of {}",
                    ROUTE_METHODS.join(", ")
                ),
            ));
        }
        let method = Ident::new(&method.to_string().to_uppercase(), method.span());
        let path = input.parse()?;
        input.parse::<Token![->]>()?;
        let response = input.parse()?;
        Ok(Self {
            name,
            fields,
            method,
            path,
            response,
        })
    }
}

pub fn expand(args: TokenStream, item: TokenStream) -> syn::Result<TokenStream> {
    let Endpoint {
        name,
        fields,
        method,
        path,
        response,
    } = syn::parse2(args)?;
    let mut function: ItemFn = syn::parse2(item)?;

    let placeholders = placeholders(&path.value());
    let (in_path, params): (Vec<Ident>, Vec<Ident>) = fields
        .iter()
        .flatten()
        .filter_map(|field| field.ident.clone())
        .partition(|ident| placeholders.contains(&ident.to_string()));
    let definition = if let Some(fields) = &fields {
        let fields = fields.iter();
        quote! { struct #name { #(#fields),* } }
    } else {
        quote! { struct #name; }
    };
    let names: Vec<LitStr> = params
        .iter()
        .map(|ident| LitStr::new(&ident.unraw().to_string(), ident.span()))
        .collect();
    let params = (!params.is_empty()).then(|| {
        quote! {
            fn params(&self) -> ::std::vec::Vec<(&'static str, ::std::string::String)> {
                ::std::vec![#((#names, self.#params.to_string())),*]
            }
        }
    });
    let endpoint: Stmt = syn::parse2(definition)?;
    let implementation: Stmt = syn::parse2(quote! {
        impl ::platform_proxmox::Endpoint for #name {
            type Response = #response;

            const METHOD: ::platform_proxmox::Method = ::platform_proxmox::Method::#method;

            fn path(&self) -> ::std::string::String {
                #(let #in_path = ::platform_proxmox::segment(&self.#in_path);)*
                ::std::format!(#path)
            }

            #params
        }
    })?;
    function
        .block
        .stmts
        .splice(0..0, [endpoint, implementation]);
    Ok(quote! { #function })
}

fn placeholders(path: &str) -> Vec<String> {
    path.split('{')
        .skip(1)
        .filter_map(|part| part.split(['}', ':']).next())
        .map(str::to_owned)
        .collect()
}

use proc_macro2::TokenStream;
use quote::quote;
use syn::{
    FieldsNamed, FnArg, GenericArgument, ImplItem, ImplItemFn, ItemImpl, Path, PathArguments,
    ReturnType, Type, Visibility,
    parse::{Parse, ParseStream},
    spanned::Spanned,
};

struct Service {
    trait_path: Path,
    fields: FieldsNamed,
}

impl Parse for Service {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        Ok(Self {
            trait_path: input.parse()?,
            fields: input.parse()?,
        })
    }
}

pub fn expand(args: TokenStream, item: TokenStream) -> syn::Result<TokenStream> {
    let Service { trait_path, fields } = syn::parse2(args)?;
    let block: ItemImpl = syn::parse2(item)?;
    let self_ty = &block.self_ty;
    let names = fields.named.iter().map(|field| &field.ident);
    let params = fields.named.iter().map(|field| {
        let name = &field.ident;
        let ty = &field.ty;
        quote!(#name: #ty)
    });
    let mut rpcs = Vec::new();
    let mut helpers = Vec::new();
    for item in &block.items {
        match item {
            ImplItem::Fn(method) if matches!(method.vis, Visibility::Public(_)) => {
                rpcs.push(rpc(method)?);
            }
            other => helpers.push(other),
        }
    }
    Ok(quote! {
        pub struct #self_ty #fields

        #[::tonic::async_trait]
        impl #trait_path for #self_ty {
            #(#rpcs)*
        }

        impl #self_ty {
            #[allow(clippy::too_many_arguments)]
            pub fn new(#(#params),*) -> Self {
                Self { #(#names),* }
            }

            #(#helpers)*
        }
    })
}

fn rpc(method: &ImplItemFn) -> syn::Result<TokenStream> {
    let signature = &method.sig;
    if signature.asyncness.is_none() {
        return Err(syn::Error::new_spanned(
            signature.fn_token,
            "an rpc method must be async",
        ));
    }
    let mut inputs = signature.inputs.iter();
    let (Some(FnArg::Receiver(_)), Some(FnArg::Typed(request))) =
        (inputs.next(), inputs.next_back())
    else {
        return Err(syn::Error::new_spanned(
            &signature.inputs,
            "an rpc method takes &self, what it needs to know of the caller, and its request message",
        ));
    };
    let callers = inputs.filter_map(|input| match input {
        FnArg::Typed(caller) => {
            let (pattern, ty) = (&caller.pat, &caller.ty);
            Some(quote! {
                let #pattern = <#ty as ::platform_config::FromCall>::from_call(&request)?;
            })
        }
        FnArg::Receiver(_) => None,
    });
    let ReturnType::Type(_, output) = &signature.output else {
        return Err(syn::Error::new(
            signature.span(),
            "an rpc method returns Result<Response, Error>",
        ));
    };
    let response = ok_type(output).ok_or_else(|| {
        syn::Error::new_spanned(output, "an rpc method returns Result<Response, Error>")
    })?;
    let name = &signature.ident;
    let pattern = &request.pat;
    let message = &request.ty;
    let body = &method.block;
    let attrs = &method.attrs;
    Ok(quote! {
        #(#attrs)*
        async fn #name(
            &self,
            request: ::tonic::Request<#message>,
        ) -> ::std::result::Result<::tonic::Response<#response>, ::tonic::Status> {
            #(#callers)*
            let #pattern: #message = request.into_inner();
            let result: #output = async move #body.await;
            ::std::result::Result::Ok(::tonic::Response::new(result?))
        }
    })
}

fn ok_type(output: &Type) -> Option<&Type> {
    let Type::Path(path) = output else {
        return None;
    };
    let segment = path.path.segments.last()?;
    let PathArguments::AngleBracketed(arguments) = &segment.arguments else {
        return None;
    };
    match arguments.args.first()? {
        GenericArgument::Type(response) => Some(response),
        _ => None,
    }
}

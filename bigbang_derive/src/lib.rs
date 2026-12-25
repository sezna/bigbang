//! Derive macros for [bigbang](https://docs.rs/bigbang), which re-exports them.

use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{parse_macro_input, Data, DeriveInput, Error, Fields, LitStr, Path};

/// Implements `AsEntity` for a struct with `radius` and `mass`, and either `position` and
/// `velocity` or `x`, `y`, `z`, `vx`, `vy` and `vz`.
#[proc_macro_derive(AsEntity, attributes(bigbang))]
pub fn derive_as_entity(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    as_entity(&input)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// Implements `Integrate` for the same structs as `AsEntity`.
#[proc_macro_derive(Integrate, attributes(bigbang))]
pub fn derive_integrate(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    integrate(&input)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// How a struct stores its position and velocity.
enum Layout {
    /// As `position` and `velocity`.
    Vectors,
    /// As `x`, `y`, `z`, `vx`, `vy` and `vz`.
    Components,
}

fn as_entity(input: &DeriveInput) -> syn::Result<TokenStream2> {
    let layout = layout(input, &["radius", "mass"])?;
    let krate = crate_path(input)?;
    let (position, velocity) = match layout {
        Layout::Vectors => (quote!(self.position), quote!(self.velocity)),
        Layout::Components => (
            quote!(#krate::Vec3::new(self.x, self.y, self.z)),
            quote!(#krate::Vec3::new(self.vx, self.vy, self.vz)),
        ),
    };
    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
    Ok(quote! {
        impl #impl_generics #krate::AsEntity for #name #ty_generics #where_clause {
            fn as_entity(&self) -> #krate::Entity {
                #krate::Entity {
                    position: #position,
                    velocity: #velocity,
                    radius: self.radius,
                    mass: self.mass,
                }
            }
        }
    })
}

fn integrate(input: &DeriveInput) -> syn::Result<TokenStream2> {
    let layout = layout(input, &[])?;
    let krate = crate_path(input)?;
    let body = match layout {
        Layout::Vectors => quote! {
            self.position = position;
            self.velocity = velocity;
        },
        Layout::Components => quote! {
            self.x = position.x;
            self.y = position.y;
            self.z = position.z;
            self.vx = velocity.x;
            self.vy = velocity.y;
            self.vz = velocity.z;
        },
    };
    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
    Ok(quote! {
        impl #impl_generics #krate::Integrate for #name #ty_generics #where_clause {
            fn set_motion(&mut self, position: #krate::Vec3, velocity: #krate::Vec3) {
                #body
            }
        }
    })
}

/// Finds out how the struct stores its motion, and checks that it has the `required` fields too.
fn layout(input: &DeriveInput, required: &[&str]) -> syn::Result<Layout> {
    let fields = match &input.data {
        Data::Struct(data) => match &data.fields {
            Fields::Named(fields) => fields,
            _ => return Err(Error::new_spanned(input, "expected named fields")),
        },
        _ => return Err(Error::new_spanned(input, "expected a struct")),
    };
    let missing = |names: &[&str]| -> Vec<String> {
        names
            .iter()
            .filter(|name| {
                !fields
                    .named
                    .iter()
                    .any(|field| field.ident.as_ref().is_some_and(|ident| ident == name))
            })
            .map(|name| format!("`{name}`"))
            .collect()
    };
    let missing_required = missing(required);
    if !missing_required.is_empty() {
        let message = format!("missing field {}", missing_required.join(", "));
        return Err(Error::new_spanned(&input.ident, message));
    }
    if missing(&["position", "velocity"]).is_empty() {
        Ok(Layout::Vectors)
    } else if missing(&["x", "y", "z", "vx", "vy", "vz"]).is_empty() {
        Ok(Layout::Components)
    } else {
        Err(Error::new_spanned(
            &input.ident,
            "expected either the fields `position` and `velocity`, \
             or `x`, `y`, `z`, `vx`, `vy` and `vz`",
        ))
    }
}

/// The path to the bigbang crate, which `#[bigbang(crate = "...")]` can change.
fn crate_path(input: &DeriveInput) -> syn::Result<TokenStream2> {
    let mut path = quote!(::bigbang);
    for attribute in &input.attrs {
        if attribute.path().is_ident("bigbang") {
            attribute.parse_nested_meta(|meta| {
                if !meta.path.is_ident("crate") {
                    return Err(meta.error("expected `crate = \"...\"`"));
                }
                let custom: Path = meta.value()?.parse::<LitStr>()?.parse()?;
                path = quote!(#custom);
                Ok(())
            })?;
        }
    }
    Ok(path)
}

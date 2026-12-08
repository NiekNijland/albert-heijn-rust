//! The resource accessors of the client: products, categories, bonus, recipes, stores,
//! delivery, search, basket, favourites and account.

mod account;
mod basket;
mod bonus;
mod categories;
mod delivery;
mod favorites;
mod products;
mod recipes;
mod search;
mod stores;

pub use account::Account;
pub use basket::{Basket, BasketItem};
pub use bonus::Bonus;
pub use categories::Categories;
pub use delivery::Delivery;
pub use favorites::Favorites;
pub use products::{ProductIter, Products};
pub use recipes::Recipes;
pub use search::Search;
pub use stores::Stores;

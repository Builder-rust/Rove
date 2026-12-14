use archive_graphql::{Schema, build_schema};
use async_graphql_axum::{GraphQLRequest, GraphQLResponse};
use axum::{Router, routing::get};
use std::sync::Arc;
use tokio::net::TcpListener;

async fn graphql_handler(
    schema: axum::extract::State<Arc<Schema>>,
    req: GraphQLRequest,
) -> GraphQLResponse {
    schema.execute(req.into_inner()).await.into()
}

async fn graphql_playground() -> &'static str {
    include_str!("../playground.html")
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let schema = Arc::new(build_schema());

    let app = Router::new()
        .route("/graphql", get(graphql_playground).post(graphql_handler))
        .route("/health", get(|| async { "ok" }))
        .with_state(schema);

    let listener = TcpListener::bind("127.0.0.1:8080").await?;
    println!("GraphQL server running on http://127.0.0.1:8080/graphql");
    println!("Playground: http://127.0.0.1:8080/graphql (GET)");
    axum::serve(listener, app).await?;
    Ok(())
}

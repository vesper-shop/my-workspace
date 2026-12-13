use futures_util::stream::{self, StreamExt};
use md_dialect::{ArticleMetadata, EmbedError, embed};
use std::collections::HashMap;

const CONCURRENCY: usize = 4;

pub(crate) async fn read(
    source: &str,
    articles: HashMap<String, ArticleMetadata>,
) -> Result<embed::Data, EmbedError> {
    let references = embed::references(source)?;
    let mut data = embed::Data {
        articles,
        ..embed::Data::default()
    };
    data.repositories = stream::iter(references.repositories.into_iter().map(|repo| async move {
        let snapshot = github::read_repository(&repo).await;
        (repo, snapshot)
    }))
    .buffer_unordered(CONCURRENCY)
    .collect()
    .await;
    data.links = stream::iter(references.links.into_iter().map(|url| async move {
        let metadata = link_preview::read(&url).await;
        (url, metadata)
    }))
    .buffer_unordered(CONCURRENCY)
    .collect()
    .await;
    data.tweets = stream::iter(references.tweets.into_iter().map(|url| async move {
        let post = link_preview::twitter::read(&url).await;
        (url, post)
    }))
    .buffer_unordered(CONCURRENCY)
    .collect()
    .await;
    data.telegram_posts =
        stream::iter(references.telegram_posts.into_iter().map(|url| async move {
            let post = link_preview::telegram::read(&url).await;
            (url, post)
        }))
        .buffer_unordered(CONCURRENCY)
        .collect()
        .await;
    if !references.stocks.is_empty() {
        match market_data::stocks::read(references.stocks.iter().cloned().collect()).await {
            Ok(report) => {
                for stock in report.stocks {
                    data.stocks.insert(stock.symbol.clone(), Ok(stock));
                }
                for failure in report.failures {
                    data.stocks.insert(failure.symbol, Err(failure.message));
                }
            }
            Err(error) => {
                for symbol in references.stocks {
                    data.stocks.insert(symbol, Err(error.clone()));
                }
            }
        }
    }
    Ok(data)
}

use crate::database::{DatabaseError, DatabaseFuture, DatabaseResult};

use super::{Builder, Column};
use crate::database::query::{embeddings, grammars::Grammar, vector};

impl Builder<'_> {
    /// 按余弦相似度筛选并将最相似的记录排在前面。
    pub fn similar_to(
        self,
        column: impl Into<Column>,
        embedding: &[f32],
        min_similarity: f64,
    ) -> Self {
        let distance = column.into().cosine_distance(embedding);
        self.filter(distance.clone().le(1.0 - min_similarity))
            .order_by(distance)
    }

    /// Adds the cosine distance to the selected columns.
    pub fn select_vector_distance(
        self,
        column: impl Into<Column>,
        vector: &[f64],
        alias: Option<&str>,
    ) -> DatabaseResult<Self> {
        let column = column.into();
        let alias = match (alias, &column) {
            (Some(alias), _) => alias.to_owned(),
            (None, Column::Identifier(name)) => {
                let name = name.rsplit('.').next().unwrap_or(name);
                format!("{name}_distance")
            }
            (None, Column::Raw(_) | Column::Computed(_)) => {
                return Err(DatabaseError::InvalidQuery(
                    "vector projection alias required",
                ));
            }
        };
        Grammar::validate_identifier(&alias)?;
        self.validate_vector(vector)?;
        Ok(self.add_select([Column::vector_distance(column, vector).alias(alias)]))
    }

    /// Filters by an inclusive cosine similarity threshold and optionally orders closest first.
    pub fn where_vector_similar_to(
        self,
        column: impl Into<Column>,
        vector: &[f64],
        min_similarity: f64,
        order: bool,
    ) -> DatabaseResult<Self> {
        let max_distance = vector::similarity_max_distance(min_similarity)?;
        let column = column.into();
        let query = self.where_vector_distance_less_than(column.clone(), vector, max_distance)?;
        if order {
            Ok(query.order_by_column(Column::vector_distance(column, vector), "asc"))
        } else {
            Ok(query)
        }
    }

    /// Keeps rows whose cosine distance is at most the given value.
    pub fn where_vector_distance_less_than(
        mut self,
        column: impl Into<Column>,
        vector: &[f64],
        max_distance: f64,
    ) -> DatabaseResult<Self> {
        self.validate_vector(vector)?;
        vector::validate_max_distance(max_distance)?;
        self.predicates =
            self.predicates
                .where_vector_distance_less_than(column, vector, max_distance);
        Ok(self)
    }

    pub fn or_where_vector_distance_less_than(
        mut self,
        column: impl Into<Column>,
        vector: &[f64],
        max_distance: f64,
    ) -> DatabaseResult<Self> {
        self.validate_vector(vector)?;
        vector::validate_max_distance(max_distance)?;
        self.predicates =
            self.predicates
                .or_where_vector_distance_less_than(column, vector, max_distance);
        Ok(self)
    }

    pub fn order_by_vector_distance(
        self,
        column: impl Into<Column>,
        vector: &[f64],
    ) -> DatabaseResult<Self> {
        self.validate_vector(vector)?;
        Ok(self.order_by_column(Column::vector_distance(column.into(), vector), "asc"))
    }

    pub async fn select_vector_distance_text(
        self,
        column: impl Into<Column> + Send,
        text: &str,
        alias: Option<&str>,
    ) -> DatabaseResult<Self> {
        let vector = self.text_vector(text).await?;
        self.select_vector_distance(column, &vector, alias)
    }

    pub async fn where_vector_similar_to_text(
        self,
        column: impl Into<Column> + Send,
        text: &str,
        min_similarity: f64,
        order: bool,
    ) -> DatabaseResult<Self> {
        vector::similarity_max_distance(min_similarity)?;
        let vector = self.text_vector(text).await?;
        self.where_vector_similar_to(column, &vector, min_similarity, order)
    }

    pub async fn where_vector_distance_less_than_text(
        self,
        column: impl Into<Column> + Send,
        text: &str,
        max_distance: f64,
    ) -> DatabaseResult<Self> {
        vector::validate_max_distance(max_distance)?;
        let vector = self.text_vector(text).await?;
        self.where_vector_distance_less_than(column, &vector, max_distance)
    }

    pub async fn or_where_vector_distance_less_than_text(
        self,
        column: impl Into<Column> + Send,
        text: &str,
        max_distance: f64,
    ) -> DatabaseResult<Self> {
        vector::validate_max_distance(max_distance)?;
        let vector = self.text_vector(text).await?;
        self.or_where_vector_distance_less_than(column, &vector, max_distance)
    }

    pub async fn order_by_vector_distance_text(
        self,
        column: impl Into<Column> + Send,
        text: &str,
    ) -> DatabaseResult<Self> {
        let vector = self.text_vector(text).await?;
        self.order_by_vector_distance(column, &vector)
    }

    pub(in crate::database) fn text_vector<'a>(
        &self,
        text: &'a str,
    ) -> DatabaseFuture<'a, DatabaseResult<Vec<f64>>> {
        let connection = self.get_connection();
        Box::pin(async move {
            let connection = connection?;
            if !(connection.is_postgres() || connection.is_mariadb()) {
                return Err(DatabaseError::UnsupportedOperation(
                    "vector distance queries",
                ));
            }
            embeddings::cached_for(connection, text).await
        })
    }

    fn validate_vector(&self, values: &[f64]) -> DatabaseResult<()> {
        if !embeddings::valid(values) {
            return Err(DatabaseError::InvalidQuery(
                "vector must contain finite values",
            ));
        }
        if let Some(connection) = self.executor.fixed() {
            connection.grammar.ensure_vector_support()?;
        }
        Ok(())
    }
}
